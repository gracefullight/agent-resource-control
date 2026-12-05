//! POL-012 item 2 through built `arcctl policy rollback` against the real
//! daemon (versions recorded by real learned steps), continued by POL-014
//! item 2 on the same learned window across a restart on another host
//! profile, and against a scripted older peer on the explicit socket that
//! does not negotiate the operation.
use crate::rig::{Rig, LINT, TEST};
use crate::{child_watchdog, coordination, instrumentation};
use arc_ipc::{Request, Response};
use serde_json::{json, Value};
const GIB: u64 = 1024 * 1024 * 1024;

use std::{
    fs,
    os::unix::{fs::DirBuilderExt, net::UnixListener},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// This host's profile read the same way the daemon reads it (sysctl).
fn os_profile() -> (u64, u64) {
    fn read<T: Default>(name: &std::ffi::CStr) -> T {
        let mut value = T::default();
        let mut size = std::mem::size_of::<T>();
        // SAFETY: a NUL-terminated name and a writable buffer of `size` bytes.
        let status = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                std::ptr::from_mut(&mut value).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(status, 0, "sysctl {name:?}");
        value
    }
    let cores: i32 = read(c"hw.logicalcpu");
    let memory: u64 = read(c"hw.memsize");
    (u64::try_from(cores).unwrap(), memory)
}

/// POL-012 item 2 with the Safety Envelope for rollback. Two rounds of
/// clean sampled runs, a Test and a Lint run in one Meter cycle each, grow
/// both learned windows 1→2→3; each step is a recorded version (Test 1 and
/// 3, Lint 2 and 4; each second step's parent is its first) learned on this
/// host's OS-read profile. `arcctl policy rollback` with a stale expected
/// version is refused with nothing changed; with the current one (Lint 4)
/// it restores the previous learned version (window 2, not L0's 1) with
/// exactly one `policy_rolled_back` row, one step inside `[1, L0]`; while
/// `learning.enabled` is OFF the same rollback is refused with nothing
/// changed (QA B3). After a restart with a 600 s `adaptive_interval_ms` on a
/// smaller profile (1 core, 1 GiB, presented only through the tuning file),
/// rolling the Test version 3 back inside the interval switches versions by
/// compare-and-set with one audit row whose `window_after` equals
/// `window_before`: the window moves neither way (R-013; on another profile
/// it could never rise). The first Lint version has no previous version;
/// the restored Lint window (2, inside its interval so not rescaled) admits
/// a second concurrent job. It continues in
/// [`host_profile`] (POL-014 item 2), whose Critical check holds the learned
/// and rescaled window alike. (`learning.enabled` OFF recording no version
/// is asserted by `bandit`.)
#[test]
fn pol_012_rollback_restores_the_previous_learned_version_and_pol_014_rescales_it_on_a_smaller_host(
) {
    let _serial = coordination::serial();
    let tuning = |interval_ms: u64| {
        json!({"min_samples": 1, "confidence_threshold": 0.5, "hysteresis_count": 1,
               "adaptive_interval_ms": interval_ms, "exploration_budget": 0})
    };
    let mut rig = Rig::start(tuning(1), "4000");
    rig.train_together(&[("test", 0), ("detekt", 0)]);
    rig.train_together(&[("test", 0), ("detekt", 0)]);
    let versions = rig.versions();
    let (cores, memory) = os_profile();
    let version = |id: u64, parent: Value, active: u64, window: u64| {
        json!({"id": id, "parent_id": parent, "active": active, "rolled_back_from": null,
               "policy_version": "arc-l1-learning-v1", "window": window,
               "cores": cores, "memory": memory})
    };
    assert_eq!(
        versions,
        [
            version(1, Value::Null, 0, 2),
            version(2, Value::Null, 0, 2),
            version(3, json!(1), 1, 3),
            version(4, json!(2), 1, 3),
        ]
    );
    let grown = rig.audits("window_grown");
    assert_eq!(grown.len(), 4);
    assert_eq!(
        (
            &grown[3]["evidence"]["policy_version_before"],
            &grown[3]["evidence"]["policy_version_after"]
        ),
        (&json!(2), &json!(4))
    );
    assert!(grown[3]["evidence"]["signature"]
        .as_str()
        .unwrap()
        .starts_with(LINT));
    assert_eq!(
        (&rig.window()["window"], &rig.window_of(LINT)["window"]),
        (&json!(3), &json!(3))
    );

    // A stale compare-and-set changes nothing.
    let stale = rig
        .daemon()
        .json(&["policy", "rollback", "--expected-version", "3"]);
    assert_eq!(stale, json!({"status": "CONFLICT", "current_version": 4}));
    assert_eq!(rig.versions(), versions);
    assert_eq!(rig.window_of(LINT)["window"], 3);
    assert!(rig.audits("policy_rolled_back").is_empty());

    // SRS 11.6 (QA B3): `learning.enabled` OFF freezes a rollback too. The
    // current version (Lint 4, with a parent) is refused before any write:
    // the reply names the refusal, arcctl exits non-zero, and the recorded
    // versions, the stored window and the audit rows are unchanged.
    rig.switch("learning.enabled", "off");
    let lint = rig.window_of(LINT);
    let refused = rig
        .daemon()
        .arcctl(&["policy", "rollback", "--expected-version", "4", "--json"]);
    assert!(!refused.status.success(), "{refused:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&refused.stdout).unwrap(),
        json!({"status": "LEARNING_DISABLED", "current_version": 4})
    );
    assert!(String::from_utf8_lossy(&refused.stderr)
        .contains(arc_ipc::learning::rollback::LEARNING_DISABLED_MESSAGE));
    assert_eq!(rig.versions(), versions);
    assert_eq!(rig.window_of(LINT), lint);
    assert!(rig.audits("policy_rolled_back").is_empty());
    // ON again, the same compare-and-set rolls back.
    rig.switch("learning.enabled", "on");

    let rolled = rig
        .daemon()
        .json(&["policy", "rollback", "--expected-version", "4"]);
    assert_eq!(
        (
            &rolled["status"],
            &rolled["from_version"],
            &rolled["to_version"],
            &rolled["policy_version"]
        ),
        (
            &json!("ROLLED_BACK"),
            &json!(4),
            &json!(2),
            &json!("arc-l1-learning-v1")
        )
    );
    let restored = rig.window_of(LINT);
    assert_eq!(
        (
            &restored["window"],
            &restored["previous_window"],
            &restored["l0_bound"]
        ),
        (&json!(2), &json!(3), &json!(4)),
        "{restored}"
    );
    let after = rig.versions();
    assert_eq!(
        (
            &after[1]["active"],
            &after[1]["rolled_back_from"],
            &after[3]["active"],
            &after[2]["active"]
        ),
        (&json!(1), &json!(4), &json!(0), &json!(1))
    );
    let audits = rig.audits("policy_rolled_back");
    assert_eq!(audits.len(), 1, "{audits:?}");
    let evidence = &audits[0]["evidence"];
    assert_eq!(
        (
            &evidence["window_before"],
            &evidence["window_after"],
            &evidence["policy_version_before"],
            &evidence["policy_version_after"],
            &evidence["confidence_permille"]
        ),
        (&json!(3), &json!(2), &json!(4), &json!(2), &json!(1000))
    );
    assert!(evidence["signature"].as_str().unwrap().starts_with(LINT));

    // R-013 for rollback: inside a 600 s interval of the Test window's last
    // change, rolling back its version 3 switches versions by compare-and-set
    // but moves the window neither way.
    rig.restart(small(600_000));
    let changed = rig.window();
    assert_eq!(changed["window"], 3, "{changed}");
    let inside = rig
        .daemon()
        .json(&["policy", "rollback", "--expected-version", "3"]);
    assert_eq!(
        (
            &inside["status"],
            &inside["from_version"],
            &inside["to_version"]
        ),
        (&json!("ROLLED_BACK"), &json!(3), &json!(1))
    );
    assert_eq!(rig.window(), changed, "no move inside the interval");
    let switched = rig.versions();
    assert_eq!(
        (
            &switched[0]["active"],
            &switched[0]["rolled_back_from"],
            &switched[2]["active"]
        ),
        (&json!(1), &json!(3), &json!(0))
    );
    let audits = rig.audits("policy_rolled_back");
    assert_eq!(audits.len(), 2, "exactly one more row: {audits:?}");
    assert_eq!(
        (
            &audits[1]["evidence"]["window_before"],
            &audits[1]["evidence"]["window_after"],
            &audits[1]["evidence"]["policy_version_before"],
            &audits[1]["evidence"]["policy_version_after"]
        ),
        (&json!(3), &json!(3), &json!(3), &json!(1))
    );
    assert!(audits[1]["evidence"]["signature"]
        .as_str()
        .unwrap()
        .starts_with(TEST));

    // The first Lint version (now the newest active) has no previous one.
    let first = rig
        .daemon()
        .json(&["policy", "rollback", "--expected-version", "2"]);
    assert_eq!(
        first,
        json!({"status": "NO_PREVIOUS_VERSION", "current_version": 2})
    );
    assert_eq!(rig.audits("policy_rolled_back").len(), 2);
    assert_eq!(rig.window_of(LINT)["window"], 2);

    // The restored learned Lint window admits a second concurrent job
    // (L0: 1); the 600 s interval holds it while both run and complete.
    let holder = rig.launch_task("detekt");
    let held = rig.running(&holder);
    let second = rig.launch_task("detekt");
    let concurrent = rig.running(&second);
    assert!(rig
        .decisions(&concurrent["id"])
        .iter()
        .any(|d| d[0] == "admit" && d[2]["window_after"] == 2));
    rig.release(&held, 0);
    rig.release(&concurrent, 0);
    assert_eq!(holder.wait().code(), Some(0));
    assert_eq!(second.wait().code(), Some(0));
    host_profile(&mut rig, (cores, memory));
}

/// The smaller host profile (1 core, 1 GiB), presented only through the
/// tuning file, with an exploration budget of 4.
fn small(interval_ms: u64) -> Value {
    json!({"min_samples": 1, "confidence_threshold": 0.5, "hysteresis_count": 1,
        "adaptive_interval_ms": interval_ms, "exploration_budget": 4,
        "exploration_confidence_threshold": 0.5,
        "host_logical_cores": 1, "host_memory_bytes": GIB})
}

/// POL-014 item 2 with the Safety Envelope for host-profile scaling, on the
/// learned Test window above (3, kept through its in-interval rollback), on
/// the smaller profile with a 600 s `adaptive_interval_ms`: with
/// `learning.enabled` OFF the learned row is frozen. With learning ON (the
/// window changed seconds ago) an admission and its completion rescale
/// nothing: no step inside the interval (R-013). After a restart with a 1 ms
/// interval the rescale toward
/// 1 moves one step per interval (SRS 11.6, QA B2): the next admission steps
/// 3→2 with exactly one `host_profile_rescaled` row and the row keeps its
/// learned profile; the admission after it (the interval elapsed, observed
/// by the first step's recorded row) steps 2→1 with its own row and takes
/// this host's profile. Each row names both profiles, never an unchanged or
/// higher window. Exploration (budget 4) is refused as low confidence
/// because the active version was learned on another profile; the rescaled
/// window makes a job wait while the first keeps running; under Critical a
/// new job waits on memory pressure, so neither the rolled-back nor the
/// rescaled value admits it.
fn host_profile(rig: &mut Rig, (cores, memory): (u64, u64)) {
    rig.switch("learning.enabled", "off");
    let learned = rig.window();
    let before = learned["window"].as_u64().unwrap();
    assert_eq!(before, 3, "{learned}");
    assert_eq!(
        (&learned["cores"], &learned["memory"]),
        (&json!(cores), &json!(memory))
    );
    let off = rig.finish(rig.launch(), 0);
    assert!(rig
        .decisions(&off["id"])
        .iter()
        .any(|d| d[0] == "admit" && d[1] == "learning_disabled"));
    assert_eq!(rig.window(), learned, "frozen while learning is OFF");
    assert!(rig.audits("host_profile_rescaled").is_empty());

    // Learning ON inside the 600 s interval of the window's last change:
    // neither the admission's rescale nor the completion moves the window,
    // so no audit row and no restamp.
    rig.switch("learning.enabled", "on");
    // Its completion settles (hooks included) before the restart below.
    let inside_launch = rig.launch();
    let inside = rig.running(&inside_launch);
    rig.release(&inside, 0);
    assert_eq!(inside_launch.wait().code(), Some(0));
    rig.settled(&inside["id"]);
    assert!(rig.decisions(&inside["id"]).iter().any(|d| d[0] == "admit"));
    assert_eq!(rig.window(), learned, "no step inside the interval");
    assert!(rig.audits("host_profile_rescaled").is_empty());

    let profiles = (
        json!({"logical_cores": 1, "memory_bytes": GIB}),
        json!({"logical_cores": cores, "memory_bytes": memory}),
    );
    let step = |audit: &Value, from: u64| {
        let evidence = &audit["evidence"];
        assert_eq!(
            (
                &evidence["window_before"],
                &evidence["window_after"],
                &evidence["host_profile"],
                &evidence["learned_host_profile"]
            ),
            (&json!(from), &json!(from - 1), &profiles.0, &profiles.1),
            "{audit}"
        );
    };
    rig.restart(small(1));
    let first_launch = rig.launch();
    let first = rig.running(&first_launch);
    let stepped = rig.window();
    assert_eq!(
        (
            &stepped["window"],
            &stepped["previous_window"],
            &stepped["cores"],
            &stepped["memory"]
        ),
        (
            &json!(before - 1),
            &json!(before),
            &json!(cores),
            &json!(memory)
        ),
        "one step, not the floor of 3 x 1/{cores}: {stepped}"
    );
    let audits = rig.audits("host_profile_rescaled");
    assert_eq!(audits.len(), 1, "{audits:?}");
    step(&audits[0], before);
    assert!(rig.explorations().is_empty(), "{:?}", rig.explorations());

    // The next step: its admission comes after the first step's recorded
    // row, so the 1 ms interval has elapsed. The rescaled window (1) holds
    // this job while the first keeps running.
    let waiting = rig.launch();
    let waiting_id = rig.until(&waiting, "registered", |_| true)["id"].clone();
    rig.decided(&waiting_id, "wait", "class_window");
    let rebased = rig.window();
    assert_eq!(
        (
            &rebased["window"],
            &rebased["previous_window"],
            &rebased["cores"],
            &rebased["memory"]
        ),
        (&json!(1), &json!(before - 1), &json!(1), &json!(GIB)),
        "{rebased}"
    );
    let audits = rig.audits("host_profile_rescaled");
    assert_eq!(audits.len(), 2, "{audits:?}");
    step(&audits[1], before - 1);
    assert!(rig.explorations().is_empty(), "{:?}", rig.explorations());

    rig.daemon().set_pressure("Critical");
    let blocked = rig.launch();
    let blocked_id = rig.until(&blocked, "registered", |_| true)["id"].clone();
    rig.decided(&blocked_id, "wait", "memory_pressure");
    assert_eq!(
        rig.until(&first_launch, "running", |_| true)["state"],
        "RUNNING"
    );
    rig.daemon().set_pressure("Normal");
    rig.release(&first, 0);
    assert_eq!(first_launch.wait().code(), Some(0));
    for launch in [waiting, blocked] {
        let job = rig.running(&launch);
        rig.release(&job, 0);
        assert_eq!(launch.wait().code(), Some(0));
    }
    let states: Vec<Value> = rig.jobs().iter().map(|j| j["state"].clone()).collect();
    assert!(states.iter().all(|s| s == "SUCCEEDED"), "{states:?}");
}

/// POL-012 item 2: against a daemon that does not negotiate
/// `policy.rollback` (a scripted older peer answering
/// `UNSUPPORTED_CAPABILITY`), built `arcctl policy rollback` reports the
/// clear unsupported result, exits non-zero and sends nothing else.
#[test]
fn pol_012_rollback_against_an_older_daemon_reports_unsupported_and_changes_nothing() {
    let _serial = coordination::serial();
    let root = std::path::PathBuf::from(format!(
        "/tmp/arc-rb-{}",
        arc_core::process_identity::random_job_id().unwrap()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let socket = root.join("s");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    // Signalled once arcctl has exited: any connection it made is queued.
    let (exited, observed_exit) = mpsc::channel::<()>();
    let peer = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        Instant::now() < deadline,
                        "watchdog: arcctl never connected"
                    );
                    thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("{e}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let request: Request = arc_ipc::read_message(&mut stream).unwrap();
        let response = Response::error(&request.request_id, arc_ipc::ERROR_UNSUPPORTED_CAPABILITY);
        arc_ipc::write_message(&mut stream, &response).unwrap();
        // Any further request would arrive on a new connection, which is
        // already in the listener's queue once arcctl has exited.
        observed_exit
            .recv_timeout(Duration::from_secs(60))
            .expect("watchdog: arcctl exit never observed");
        let extra = match listener.accept() {
            Ok(_) => 1,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => 0,
            Err(e) => panic!("{e}"),
        };
        (request.operation, request.payload, extra)
    });
    let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
    command
        .env_clear()
        .env("HOME", &root)
        .env("PATH", "/usr/bin:/bin")
        .env(arc_core::ARC_SOCKET_PATH, &socket)
        .current_dir(&root)
        .args(["policy", "rollback", "--expected-version", "3", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    instrumentation::forward(&mut command);
    let output = child_watchdog::output(&mut command, "arcctl policy rollback").unwrap();
    exited.send(()).unwrap();
    let (operation, payload, extra) = peer.join().unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(arc_ipc::learning::rollback::UNSUPPORTED_MESSAGE),
        "{stderr}"
    );
    assert_eq!(operation, "policy.rollback");
    assert_eq!(payload, json!({"expected_version": 3}));
    assert_eq!(extra, 0, "no retry with another operation");
}
