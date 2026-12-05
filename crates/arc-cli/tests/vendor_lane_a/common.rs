//! The production-path journeys Lane A runs for each of its vendors, through
//! the shared harness: the installed hook in a temporary HOME, built
//! `arcctl`, a real daemon and the offline `cargo` stub. A vendor module
//! supplies only its documented facts ([`Vendor`]).
use crate::vendor_lane_support::{
    assert_unchanged, eventually, existing_hook::event_key, json, quoted_arcctl, snapshot, Lane,
};
use arc_ipc::plugins::{
    health::{HealthReport, HealthState},
    VendorId,
};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

/// One Lane A vendor's documented facts.
pub struct Vendor {
    pub id: VendorId,
    /// The user-scope and the workspace-scope file ARC installs into.
    pub files: fn(&Lane) -> [PathBuf; 2],
    /// Files the user already has, in the installers' canonical form, that
    /// install and uninstall must leave byte for byte (the `files` too, when
    /// they already exist).
    pub originals: fn(&Lane) -> Vec<(PathBuf, Value)>,
    /// ARC's hook command recorded in an installed file.
    pub installed: fn(&Value) -> String,
    /// An installed file with ARC's entry (and a container only ARC made)
    /// taken out, after checking that ARC's entry is the last one.
    pub strip: fn(Value) -> Value,
    /// The vendor's PreToolUse event for `command` in `cwd`.
    pub event: fn(cwd: &Path, session: &str, tool_call: &str, command: &str) -> Value,
    /// The managed command in the hook's `reply` to `event`, after checking
    /// the documented response shape and that nothing else changed.
    pub reply: fn(reply: &Value, event: &Value) -> String,
}

const SESSION: &str = "5f0c2a9e-arc-lane-a-session-7d41";
const TOOL_CALL: &str = "toolu_lane_a_01HZX3K9";
const TRACKING_UNAVAILABLE: &str = "TRACKING_UNAVAILABLE\nCommand started. ARC tracking is unavailable. A lifecycle record may be absent.\nDo not launch another copy to recover tracking.\n";

fn canonical(value: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(value).unwrap();
    bytes.push(b'\n');
    bytes
}

/// Write the user's files; every path the round trip must restore.
fn prepare(lane: &Lane, vendor: &Vendor) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = (vendor.files)(lane).into();
    for (path, value) in (vendor.originals)(lane) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, canonical(&value)).unwrap();
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// The `Undo:` line of an install notice, verbatim.
fn undo(notice: &str) -> String {
    notice
        .lines()
        .find_map(|line| line.strip_prefix("Undo: "))
        .unwrap_or_else(|| panic!("no Undo line: {notice}"))
        .to_owned()
}

/// VND-002, VND-005 (and the VND-008 consent): the notice and a dry run
/// write nothing; install writes only ARC's entry in both scopes, keeping
/// every user value and the user's hook order; `plugins health` passes for
/// the installed hook; the printed Undo commands, run verbatim, restore
/// every file byte for byte.
pub fn install_round_trip(vendor: &Vendor) {
    let lane = Lane::start();
    let id = vendor.id.as_str();
    let paths = prepare(&lane, vendor);
    let before = snapshot(&paths);
    let [user, workspace] = (vendor.files)(&lane);
    let project = lane.project.to_str().unwrap();

    let dry = lane.arcctl_ok(&["hooks", "install", id, "--scope", "user", "--dry-run"]);
    let dry = stderr(&dry);
    assert!(dry.contains("Nothing has been written yet."), "{dry}");
    assert!(dry.contains(&user.display().to_string()), "{dry}");
    assert!(dry.ends_with("Dry run: nothing was written.\n"), "{dry}");
    assert_eq!(snapshot(&paths), before, "a dry run writes nothing");

    let mut undos = Vec::new();
    for (args, path) in [
        (vec!["--scope", "user"], &user),
        (
            vec!["--scope", "workspace", "--workspace", project],
            &workspace,
        ),
    ] {
        let mut command = vec!["hooks", "install", id];
        command.extend(args);
        let output = stderr(&lane.arcctl_ok(&command));
        let notice = output.find("ARC hook install notice for ").expect(&output);
        let done = output.find("Installed the ARC hook for ").expect(&output);
        assert!(notice < done, "the notice precedes the write: {output}");
        assert!(output[notice..done].contains(&path.display().to_string()));
        undos.push(undo(&output));
    }
    assert_eq!(
        undos[0],
        format!("arcctl hooks uninstall {id} --scope user"),
        "the Undo line names the wire id"
    );

    // Every other file is untouched; only ARC's entry was added, after the
    // user's own, in both scopes.
    assert_eq!(
        snapshot(&paths[2..]),
        before[2..],
        "unrelated files unchanged"
    );
    for (path, original) in [&user, &workspace].into_iter().zip(&before) {
        let installed = read(path);
        let command = (vendor.installed)(&installed);
        assert!(command.starts_with(&quoted_arcctl()), "{command}");
        assert!(
            command.contains(&format!(" hooks run {id} # ARC ")),
            "{command}"
        );
        if let Some(bytes) = &original.1 {
            let user_value: Value = serde_json::from_slice(bytes).unwrap();
            assert_eq!((vendor.strip)(installed), user_value);
        }
    }

    // plugins health probes the installed user hook end to end.
    let tmp = lane.scratch("tmp");
    fs::create_dir(&tmp).unwrap();
    let mut health = lane.daemon.arcctl(&lane.project);
    health
        .args(["plugins", "health", "--json"])
        .env("TMPDIR", &tmp);
    let health = lane.daemon.output(&mut health, "plugins health");
    let report: HealthReport = serde_json::from_slice(&health.stdout)
        .unwrap_or_else(|error| panic!("{error}: {health:?}"));
    let entry = report
        .vendors
        .iter()
        .find(|v| v.vendor == vendor.id)
        .unwrap();
    assert_eq!(entry.health, HealthState::Pass, "{health:?}");
    assert!(entry.probe_job_id.is_some(), "{entry:?}");
    assert!(entry.override_warnings.is_empty(), "{entry:?}");

    // The printed Undo commands, verbatim, with `arcctl` on PATH.
    symlink(
        env!("CARGO_BIN_EXE_arcctl"),
        lane.daemon.fixture.root.join("bin/arcctl"),
    )
    .unwrap();
    for undo in &undos {
        let output = lane
            .daemon
            .output(&mut lane.shell(&lane.project, undo), "verbatim undo");
        assert!(output.status.success(), "{undo}: {output:?}");
    }
    assert_eq!(snapshot(&paths), before, "original bytes in both scopes");
    for path in [&user, &workspace] {
        let mut sidecar = path.as_os_str().to_os_string();
        sidecar.push(format!(".arc-{id}-id"));
        assert!(!PathBuf::from(sidecar).exists());
    }
}

/// The managed command the installed user hook returns for `event`.
fn ask(lane: &Lane, vendor: &Vendor, hook: &str, event: &Value) -> String {
    let reply = lane.run_hook(hook, &json(event), &lane.project);
    assert!(reply.status.success(), "{reply:?}");
    let reply: Value =
        serde_json::from_slice(&reply.stdout).unwrap_or_else(|error| panic!("{error}: {reply:?}"));
    (vendor.reply)(&reply, event)
}

/// VND-009 items 1-2, AT-PLG-01 item 2: the installed hook's rewrite waits
/// on a held Build permit, then runs exactly once with the direct run's
/// argv, cwd, environment, streams and exit status, as one job attributed
/// to the vendor and its session digest; a duplicated delivery names the
/// same event and joins that job; no raw id reaches the database. With the
/// vendor's switch OFF the hook passes the event through and no job exists
/// for it (VND-007); with the daemon unreachable the managed command still
/// runs once, unchanged (fail-open).
pub fn rewrite_journey(vendor: &Vendor) {
    let mut lane = Lane::start();
    let id = vendor.id.as_str();
    prepare(&lane, vendor);
    lane.arcctl_ok(&["hooks", "install", id, "--scope", "user"]);
    let [user, _] = (vendor.files)(&lane);
    let hook = (vendor.installed)(&read(&user));

    let expected = lane.direct("cargo build");
    assert_eq!(lane.stub.count(), 1);
    let event = (vendor.event)(&lane.project, SESSION, TOOL_CALL, "cargo build");
    let managed = ask(&lane, vendor, &hook, &event);
    assert!(managed.starts_with(&quoted_arcctl()), "{managed}");
    assert!(
        managed.contains(&format!(" --arc-vendor {id} ")),
        "{managed}"
    );
    assert!(managed.ends_with(" -- cargo build"), "{managed}");
    let duplicate = ask(&lane, vendor, &hook, &event);
    assert_eq!(
        event_key(&duplicate),
        event_key(&managed),
        "one event, one key"
    );
    assert_eq!(lane.stub.count(), 1, "the hook itself ran nothing");

    let holder = lane.hold_build_permit();
    let mut run = lane.spawn(&lane.project, &managed, &[]);
    eventually("the managed build is queued behind the holder", || {
        lane.queued() == 1
    });
    assert_eq!(lane.stub.count(), 1, "the managed build waits");
    holder.release();
    let status = run.wait("managed build");
    assert_eq!(lane.stub.count(), 2, "exactly one start");
    let ran = lane.stub.last(run.stdout(), run.stderr(), status.code());
    assert!(assert_unchanged(ran, &expected), "it waited in the queue");
    let attributed =
        format!("SELECT count(*) FROM jobs WHERE vendor_ext='{id}' AND session_key IS NOT NULL");
    assert_eq!(lane.sqlite(&attributed), "1");
    assert_eq!(lane.jobs(), 2, "the holder and the one managed job");

    // The redelivery runs its tool once, waits for nothing and joins the job.
    let mut again = lane.spawn(&lane.project, &duplicate, &[]);
    let status = again.wait("duplicate delivery");
    assert_eq!(lane.stub.count(), 3);
    let ran = lane
        .stub
        .last(again.stdout(), again.stderr(), status.code());
    assert!(
        !assert_unchanged(ran, &expected),
        "the redelivery did not queue"
    );
    assert_eq!(lane.jobs(), 2, "a duplicated event yields one job");
    assert_eq!(lane.sqlite(&attributed), "1");
    let duplicates = "SELECT count(*) FROM audit_events WHERE event_type='HOOK_EVENT_DUPLICATE'";
    assert_eq!(lane.sqlite(duplicates), "1");
    assert_no_raw_ids(&lane);

    // Switch OFF: the event passes through and ARC records nothing.
    lane.arcctl_ok(&["plugins", "disable", id]);
    let off = (vendor.event)(&lane.project, SESSION, "toolu_lane_a_off", "cargo build");
    let reply = lane.run_hook(&hook, &json(&off), &lane.project);
    assert!(reply.status.success(), "{reply:?}");
    assert!(reply.stdout.is_empty(), "{reply:?}");
    assert_eq!((lane.jobs(), lane.stub.count()), (2, 3));
    lane.arcctl_ok(&["plugins", "enable", id]);

    // Daemon unreachable: the rewrite still runs its tool once, unchanged.
    lane.daemon.stop();
    let open = (vendor.event)(&lane.project, SESSION, "toolu_lane_a_open", "cargo build");
    let managed = ask(&lane, vendor, &hook, &open);
    assert!(!managed.contains(" --arc-vendor "), "{managed}");
    let output = lane
        .daemon
        .output(&mut lane.shell(&lane.project, &managed), "fail-open run");
    assert_eq!(lane.stub.count(), 4, "fail-open runs the tool once");
    let mut ran = lane
        .stub
        .last(output.stdout, output.stderr, output.status.code());
    let stderr = String::from_utf8(ran.stderr.clone()).unwrap();
    assert_eq!(stderr, format!("{TRACKING_UNAVAILABLE}stub-err\n"));
    ran.stderr = expected.stderr.clone();
    ran.env.remove("ARC_TRAFFIC_LINEAGE");
    assert_eq!(ran, expected);
}

/// Neither raw id of the delivered event is in the daemon's database files.
fn assert_no_raw_ids(lane: &Lane) {
    let database = &lane.daemon.fixture.database;
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut path = database.as_os_str().to_os_string();
        path.push(suffix);
        let Ok(bytes) = fs::read(PathBuf::from(path)) else {
            continue;
        };
        for raw in [SESSION, TOOL_CALL] {
            assert!(
                !bytes.windows(raw.len()).any(|w| w == raw.as_bytes()),
                "raw id {raw} stored in {}{suffix}",
                database.display()
            );
        }
    }
}
