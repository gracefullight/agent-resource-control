use arc_ipc::meter::savings::ComparisonObservation;
use serde_json::Value;
#[allow(clippy::duplicate_mod)]
#[path = "../support/journey.rs"]
mod journey;
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use std::{
    fs,
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
#[path = "phase1_savings/cancellation.rs"]
mod cancellation;

const SCRIPT: &str = "#!/bin/sh\nprintf 'started %s\\n' \"$$\" >> \"$FIXTURE_MARKER\"\nif [ -n \"$FIXTURE_GATE\" ]; then while [ ! -e \"$FIXTURE_GATE\" ]; do kill -0 \"$FIXTURE_OWNER\" 2>/dev/null || exit 70; done; fi\nif [ -n \"$FIXTURE_SIGNAL\" ]; then kill -s \"$FIXTURE_SIGNAL\" \"$$\"; fi\nexit \"${FIXTURE_EXIT:-0}\"\n";

/// A workload may run in its own process group under `arcctl exec`, outside
/// the observer's watchdog group, and its descendants may outlive it. On every
/// exit path, including a panic or watchdog failure, release its gate and kill
/// the workload and each separately captured descendant, with their current
/// trees, only while each recorded identity still matches. No group is
/// signalled. The scripts also exit once the owning test process is gone.
struct Workload {
    gate: Option<PathBuf>,
    identity: Option<ProcessIdentity>,
    others: Vec<ProcessIdentity>,
}
impl Drop for Workload {
    fn drop(&mut self) {
        if let Some(gate) = &self.gate {
            let _ = fs::write(gate, b"release");
        }
        for identity in self.identity.iter().chain(&self.others) {
            let mut descendants = arc_platform::process_tree::read_tree(identity);
            descendants.reverse();
            for process in descendants {
                if process.identity.pid != identity.pid
                    && probe_live(&process.identity) == IdentityStatus::VerifiedMatch
                {
                    unsafe { libc::kill(process.identity.pid as i32, libc::SIGKILL) };
                }
            }
            if probe_live(identity) == IdentityStatus::VerifiedMatch {
                unsafe { libc::kill(identity.pid as i32, libc::SIGKILL) };
            }
        }
    }
}
fn starts(f: &crate::runtime::Fixture) -> Vec<u32> {
    fs::read_to_string(f.root.join("starts"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.strip_prefix("started ").unwrap().parse().unwrap())
        .collect()
}
/// Spawn one gated observation and return once its single workload started.
fn gated(
    f: &crate::runtime::Fixture,
    script: &Path,
    mode: &str,
    gate: &str,
) -> (crate::runtime::child_watchdog::Owned, Workload, PathBuf) {
    let before = starts(f).len();
    let gate = f.root.join(gate);
    let stderr = f.root.join(format!("{}-stderr", gate.display()));
    let mut workload = Workload {
        gate: Some(gate.clone()),
        identity: None,
        others: Vec::new(),
    };
    let mut cmd = cli(f);
    cmd.args([
        "meter",
        "savings",
        "observe",
        "--mode",
        mode,
        "--scope",
        "fixture-scope",
        "--",
    ])
    .arg(script)
    .arg("same")
    .env("FIXTURE_MARKER", f.root.join("starts"))
    .env("FIXTURE_OWNER", std::process::id().to_string())
    .env("FIXTURE_EXIT", "0")
    .env("FIXTURE_GATE", &gate)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(fs::File::create(&stderr).unwrap());
    let observer = crate::runtime::child_watchdog::Owned::spawn(&mut cmd).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let pid = loop {
        if let Some(pid) = starts(f).get(before) {
            break *pid;
        }
        assert!(Instant::now() < deadline, "gated workload did not start");
        std::thread::yield_now();
    };
    workload.identity = Some(ProcessIdentity::capture(pid).expect("running gated workload"));
    (observer, workload, stderr)
}
fn wait_guarded(
    observer: &mut crate::runtime::child_watchdog::Owned,
    workload: &mut Option<Workload>,
    label: &str,
) -> std::io::Result<std::process::ExitStatus> {
    let pid = observer.child.id();
    let mut states = String::new();
    observer
        .wait_for_with_cleanup(label, Duration::from_secs(60), || {
            states = process_states(pid);
            cleanup_watchdog_workload(workload);
        })
        .map_err(|error| {
            // Name which process held the run, and whether it was stopped
            // (`T` in STAT), before the cleanup killed the tree.
            std::io::Error::new(error.kind(), format!("{error}; tree at expiry:\n{states}"))
        })
}
/// `pid PPID PGID STAT COMMAND` of `root` and its descendants, from `ps`.
fn process_states(root: u32) -> String {
    let output = Command::new("/bin/ps")
        .env_clear()
        .args(["-A", "-o", "pid=,ppid=,pgid=,stat=,comm="])
        .output();
    let Ok(output) = output else {
        return "ps unavailable".into();
    };
    let rows: Vec<(u32, u32, String)> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?.parse().ok()?;
            let ppid = fields.next()?.parse().ok()?;
            Some((pid, ppid, line.trim().to_owned()))
        })
        .collect();
    let mut tree = vec![root];
    let mut index = 0;
    while index < tree.len() {
        let parent = tree[index];
        tree.extend(rows.iter().filter(|r| r.1 == parent).map(|r| r.0));
        index += 1;
    }
    rows.iter()
        .filter(|r| tree.contains(&r.0))
        .map(|r| r.2.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}
fn cleanup_watchdog_workload(workload: &mut Option<Workload>) {
    drop(workload.take());
}
fn audit_count(db: &rusqlite::Connection) -> i64 {
    db.query_row(
        "SELECT count(*) FROM audit_events WHERE event_type='savings.observation.v1'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}
/// SIGTERM to the observer reaches the started workload, which is reaped
/// before the observer exits; nothing is recorded and nothing restarts.
fn cancel(f: &crate::runtime::Fixture, db: &rusqlite::Connection, script: &Path, mode: &str) {
    let recorded = audit_count(db);
    let count = starts(f).len();
    let (mut observer, workload, stderr) = gated(f, script, mode, &format!("cancel-{mode}"));
    let mut workload = Some(workload);
    let identity = workload.as_ref().unwrap().identity.clone().unwrap();
    unsafe { libc::kill(observer.child.id() as i32, libc::SIGTERM) };
    let status = wait_guarded(
        &mut observer,
        &mut workload,
        "cancelled savings observation",
    )
    .unwrap();
    assert_eq!(status.signal(), Some(libc::SIGTERM), "{status:?}");
    let deadline = Instant::now() + Duration::from_secs(60);
    while probe_live(&identity) == IdentityStatus::VerifiedMatch {
        assert!(
            Instant::now() < deadline,
            "cancelled workload still running"
        );
        std::thread::yield_now();
    }
    let text = fs::read_to_string(stderr).unwrap();
    assert!(text.contains("SAVINGS_CANCELLED"), "{text}");
    assert!(!text.contains("ARC savings observation:"), "{text}");
    assert_eq!(audit_count(db), recorded);
    assert_eq!(
        starts(f).len(),
        count + 1,
        "workload started more than once"
    );
    drop(workload);
}

fn cli(f: &crate::runtime::Fixture) -> Command {
    let mut c = Command::new(journey::binary("arcctl"));
    let home = f.root.join("home");
    fs::create_dir_all(&home).unwrap();
    c.env_clear()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("PATH", "/usr/bin:/bin")
        .env(arc_core::ARC_SOCKET_PATH, &f.socket)
        .env(arc_core::ARC_DB_PATH, &f.database)
        .current_dir(&f.root);
    crate::runtime::instrumentation::forward(&mut c);
    c
}
fn parse_observation(stderr: &[u8]) -> ComparisonObservation {
    let text = std::str::from_utf8(stderr).unwrap();
    let line = text
        .lines()
        .find_map(|s| s.strip_prefix("ARC savings observation: "))
        .unwrap_or_else(|| panic!("missing observation: {text}"));
    serde_json::from_str(line).unwrap()
}
fn observe(
    f: &crate::runtime::Fixture,
    script: &Path,
    mode: &str,
    arg: &str,
    code: &str,
) -> ComparisonObservation {
    let mut command = cli(f);
    command
        .args([
            "meter",
            "savings",
            "observe",
            "--mode",
            mode,
            "--scope",
            "fixture-scope",
            "--",
        ])
        .arg(script)
        .arg(arg)
        .env("FIXTURE_MARKER", f.root.join("starts"))
        .env("FIXTURE_OWNER", std::process::id().to_string())
        .env("FIXTURE_EXIT", code);
    let output =
        crate::runtime::child_watchdog::output(&mut command, "savings explicit observation")
            .unwrap();
    assert_eq!(
        output.status.code(),
        Some(code.parse().unwrap()),
        "{output:?}"
    );
    parse_observation(&output.stderr)
}
fn observe_signal(f: &crate::runtime::Fixture, script: &Path, mode: &str) -> ComparisonObservation {
    let mut command = cli(f);
    command
        .args([
            "meter",
            "savings",
            "observe",
            "--mode",
            mode,
            "--scope",
            "fixture-scope",
            "--",
        ])
        .arg(script)
        .arg("same")
        .env("FIXTURE_MARKER", f.root.join("starts"))
        .env("FIXTURE_OWNER", std::process::id().to_string())
        .env("FIXTURE_SIGNAL", "TERM");
    let output =
        crate::runtime::child_watchdog::output(&mut command, "signaled savings observation")
            .unwrap();
    assert_eq!(output.status.signal(), Some(libc::SIGTERM), "{output:?}");
    parse_observation(&output.stderr)
}
/// Observe a shell whose program is in `args` or, when given, on stdin.
fn observe_shell(
    f: &crate::runtime::Fixture,
    mode: &str,
    args: &[&str],
    stdin: Option<&[u8]>,
) -> ComparisonObservation {
    let mut command = cli(f);
    command
        .args([
            "meter",
            "savings",
            "observe",
            "--mode",
            mode,
            "--scope",
            "fixture-scope",
            "--",
        ])
        .args(args)
        .env("FIXTURE_MARKER", f.root.join("starts"))
        .env("FIXTURE_OWNER", std::process::id().to_string());
    let output = match stdin {
        Some(program) => {
            journey::output_with_input(&mut command, program, "stdin shell observation")
        }
        None => crate::runtime::child_watchdog::output(&mut command, "inline shell observation")
            .unwrap(),
    };
    assert!(output.status.success(), "{output:?}");
    parse_observation(&output.stderr)
}
fn compare(f: &crate::runtime::Fixture, baseline: &str, on: &str) -> Value {
    let output = crate::runtime::child_watchdog::output(
        cli(f).args([
            "meter",
            "savings",
            "compare",
            "--baseline",
            baseline,
            "--observation",
            on,
            "--json",
        ]),
        "savings comparison",
    )
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    arc_ipc::meter::savings::decode_report(&value).unwrap();
    value
}
fn stored(db: &rusqlite::Connection, id: &str) -> ComparisonObservation {
    let payload: String = db.query_row("SELECT payload_redacted_json FROM audit_events WHERE event_type='savings.observation.v1' AND id=?1", [id], |r| r.get(0)).unwrap();
    serde_json::from_str(&payload).unwrap()
}

#[test]
fn dec_010_item_3_estimate() {
    let _serial = crate::support::serial();
    let f = crate::runtime::Fixture::new();
    let script = f.root.join("offline-workload");
    fs::write(&script, SCRIPT).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let mut daemon = f.spawn_isolated("");
    let off = observe(&f, &script, "off", "same", "0");
    let on = observe(&f, &script, "on", "same", "0");
    let db = rusqlite::Connection::open(&f.database).unwrap();
    let recorded_off = stored(&db, &off.id);
    let recorded_on = stored(&db, &on.id);
    assert_eq!(recorded_off, off);
    assert_eq!(recorded_on, on);
    let raw_payload: String = db
        .query_row(
            "SELECT payload_redacted_json FROM audit_events WHERE id=?1",
            [&off.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!raw_payload.contains("fixture-scope"));
    assert!(!raw_payload.contains(script.to_str().unwrap()));
    assert!(!raw_payload.contains("same"));
    assert!(off.managed_job_id.is_none());
    let managed_id = on.managed_job_id.as_deref().expect("recorded ARC-on job");
    let (child, outcome, code): (Option<i64>, Option<String>, Option<i64>) = db.query_row(
        "SELECT l.child_pid,l.outcome_kind,j.exit_code FROM job_lifecycle l JOIN jobs j ON j.id=l.job_id WHERE j.id=?1",
        [managed_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ).unwrap();
    assert!(child.is_some());
    assert_eq!((outcome.as_deref(), code), (Some("EXITED"), Some(0)));
    let matched = compare(&f, &off.id, &on.id);
    assert_eq!(matched["estimate"]["availability"], "available");
    assert_eq!(matched["estimate"]["label"], "Estimated");
    let expected = recorded_off.elapsed_ns as i64 - recorded_on.elapsed_ns as i64;
    assert_eq!(matched["estimate"]["saved_ns"], expected);
    assert!(
        (matched["estimate"]["saved_percent"].as_f64().unwrap()
            - 100.0 * expected as f64 / recorded_off.elapsed_ns as f64)
            .abs()
            < 1e-9
    );
    assert_eq!(
        matched["estimate"]["model_basis"],
        "monotonic_spawn_to_exit_wall_time"
    );
    assert_eq!(matched["reclaimed_availability"], "unavailable");
    assert!(matched["reclaimed_bytes"].is_null());

    let different = observe(&f, &script, "off", "different", "0");
    assert_eq!(
        compare(&f, &different.id, &on.id)["estimate"]["reason"],
        "workload_mismatch"
    );
    // The same path, argv, cwd and scope with edited content is another workload.
    assert!(off.workload_revision.is_some());
    assert_eq!(off.workload_revision, on.workload_revision);
    fs::write(&script, format!("{SCRIPT}# edited in place\n")).unwrap();
    let edited = observe(&f, &script, "on", "same", "0");
    assert_eq!(edited.workload_digest, off.workload_digest);
    assert_ne!(edited.workload_revision, off.workload_revision);
    assert_eq!(
        compare(&f, &off.id, &edited.id)["estimate"]["reason"],
        "workload_revision_mismatch"
    );
    fs::write(&script, SCRIPT).unwrap();
    let failed = observe(&f, &script, "on", "same", "17");
    assert_eq!(
        compare(&f, &off.id, &failed.id)["estimate"]["reason"],
        "outcome_or_basis_mismatch"
    );
    assert_eq!(
        compare(&f, &"0".repeat(32), &on.id)["estimate"]["reason"],
        "missing_baseline"
    );

    // Hold a real single on-run after its observed start for longer than the
    // recorded baseline, so the negative result is independent of host speed.
    let (mut held, workload, stderr) = gated(&f, &script, "on", "release-gate");
    let mut workload = Some(workload);
    let observed_start = Instant::now();
    let deadline = observed_start + Duration::from_secs(60);
    while observed_start.elapsed().as_nanos() <= u128::from(off.elapsed_ns) + 1_000_000 {
        assert!(Instant::now() < deadline, "held workload deadline");
        std::thread::yield_now();
    }
    fs::write(workload.as_ref().unwrap().gate.as_ref().unwrap(), b"release").unwrap();
    assert!(
        wait_guarded(&mut held, &mut workload, "held savings observation")
            .unwrap()
            .success()
    );
    drop(workload);
    let slow = parse_observation(&fs::read(stderr).unwrap());
    let negative = compare(&f, &off.id, &slow.id);
    assert!(
        negative["estimate"]["saved_ns"].as_i64().unwrap() < 0,
        "{negative}"
    );
    assert!(negative["estimate"]["saved_percent"].as_f64().unwrap() < 0.0);
    assert_eq!(starts(&f).len(), 6);
    // A shell program given as a string or read from standard input hides the
    // executable it runs from argv. Editing that script at the same path
    // between the runs must never produce a comparable observation.
    let program: &[u8] = b"./offline-workload same\n";
    for (args, stdin) in [
        (&["/bin/sh", "-c", "./offline-workload same"][..], None),
        (&["/bin/sh", "-s"], Some(program)),
        (&["/bin/sh"], Some(program)),
    ] {
        let before = starts(&f).len();
        let opaque_off = observe_shell(&f, "off", args, stdin);
        fs::write(&script, format!("{SCRIPT}# edited shell dependency\n")).unwrap();
        let opaque_on = observe_shell(&f, "on", args, stdin);
        fs::write(&script, SCRIPT).unwrap();
        assert_eq!(starts(&f).len(), before + 2, "{args:?} ran each workload once");
        assert_eq!(opaque_off.workload_digest, opaque_on.workload_digest);
        assert_eq!(opaque_off.workload_revision, None, "{args:?}");
        assert_eq!(opaque_on.workload_revision, None, "{args:?}");
        assert_eq!(
            compare(&f, &opaque_off.id, &opaque_on.id)["estimate"]["reason"],
            "workload_revision_unverified",
            "{args:?}"
        );
    }
    cancel(&f, &db, &script, "off");
    cancel(&f, &db, &script, "on");
    let signaled_off = observe_signal(&f, &script, "off");
    let signaled_on = observe_signal(&f, &script, "on");
    assert_eq!(
        compare(&f, &signaled_off.id, &signaled_on.id)["estimate"]["availability"],
        "available"
    );

    // Fixture records one allocated-byte reclaim and one incomplete operation.
    let now = arc_ipc::locality::now_ms().unwrap() as i64;
    db.execute("INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,state) VALUES('fixture-resource','CACHE','fixture','PROVEN','RECLAIMED')", []).unwrap();
    db.execute("INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,ended_at,reclaimed_allocated_bytes) VALUES('fixture-gc-1','fixture-resource','TEST','fixture','RECLAIMED',?1,4096)", [now - 1]).unwrap();
    db.execute("INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,ended_at,reclaimed_allocated_bytes) VALUES('fixture-gc-2','fixture-resource','TEST','fixture','PARTIAL_FAILURE',?1,NULL)", [now - 1]).unwrap();
    let reclaimed = compare(&f, &off.id, &on.id);
    assert_eq!(reclaimed["reclaimed_bytes"], 4096);
    assert_eq!(reclaimed["reclaimed_label"], "Measured");
    assert_eq!(reclaimed["reclaimed_availability"], "partial");
    assert_eq!(reclaimed["reclaimed_measured_operations"], 1);
    assert_eq!(reclaimed["reclaimed_eligible_operations"], 2);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}
