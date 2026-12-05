use crate::{
    child_watchdog, coordination, instrumentation,
    receiver::Receiver,
    support::{counter, events_with, status, wait_queued, wait_status, wait_ticks, wired},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::{
        docker::UnavailableReason,
        telemetry::{
            decode_batch, SizeRange, SweepCompleted, SweepUnavailable, TelemetryEvent, SIZE_RANGES,
        },
        SweepKind,
    },
};
use std::{
    ffi::CString,
    fs,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const DAY: u64 = 24 * 60 * 60;
/// Names that must never reach the endpoint: the fixture's repositories,
/// files, Docker host and stub.
const FIXTURE_NAMES: [&str; 8] = [
    "ledger-service",
    "ledger-batch",
    "main.rs",
    "big.bin",
    "build01",
    "ssh://",
    "docker-mode",
    "/bin/docker",
];

fn forbidden() -> Vec<String> {
    FIXTURE_NAMES.map(str::to_owned).to_vec()
}

fn git(home: &Path, dir: &Path, args: &[&str]) {
    let mut command = Command::new("/usr/bin/git");
    command
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=ARC Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "commit.gpgsign=false",
        ])
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null());
    instrumentation::forward(&mut command);
    let output = child_watchdog::output(&mut command, &format!("git {args:?}")).unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'a'; bytes]).unwrap();
}

/// A committed repository with one gitignored build output directory per
/// name in `outputs`, 1 MiB each.
fn repo(home: &Path, path: &Path, outputs: &[&str]) {
    fs::create_dir_all(path).unwrap();
    git(home, path, &["init", "-q"]);
    let ignore: String = outputs.iter().map(|name| format!("{name}/\n")).collect();
    fs::write(path.join(".gitignore"), ignore).unwrap();
    write(&path.join("src/main.rs"), 64);
    git(home, path, &["add", "-A"]);
    git(home, path, &["commit", "-q", "-m", "fixture"]);
    for name in outputs {
        write(&path.join(name).join("big.bin"), 1 << 20);
    }
}

fn set_times(path: &Path, days: u64) {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - days * DAY;
    let name = CString::new(path.as_os_str().as_bytes()).unwrap();
    let time = libc::timespec {
        tv_sec: seconds as i64,
        tv_nsec: 0,
    };
    // SAFETY: name is NUL terminated and the times are two valid timespecs.
    let result = unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            name.as_ptr(),
            [time, time].as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    assert_eq!(result, 0, "utimensat {}", path.display());
}

/// Age a whole tree, `.git` included (children first, so a directory keeps
/// its own past time).
fn age(path: &Path, days: u64) {
    if fs::symlink_metadata(path).unwrap().is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            age(&entry.unwrap().path(), days);
        }
    }
    set_times(path, days);
}

fn stale(home: &Path, work: &Path, name: &str, outputs: &[&str]) {
    let path = work.join(name);
    repo(home, &path, outputs);
    age(work, 31);
}

/// Wait until the receiver holds an event matching `pick`; the whole
/// request log is scanned for forbidden values on the way.
fn wait_event(
    receiver: &Receiver,
    daemon: &SweepDaemon,
    what: &str,
    count: usize,
    pick: impl Fn(&TelemetryEvent) -> bool,
) -> Vec<TelemetryEvent> {
    // Count leniently under the receiver's lock; the strict decode and the
    // forbidden-value scan run on the final log, outside it.
    receiver.wait_until(what, |requests, _, _| {
        requests
            .iter()
            .filter_map(|request| decode_batch(&request.body).ok())
            .flatten()
            .filter(|(_, event)| pick(event))
            .count()
            >= count
    });
    events_with(&receiver.requests(), daemon, &forbidden())
}

fn is_completed(event: &TelemetryEvent) -> bool {
    matches!(event, TelemetryEvent::SweepCompleted(_))
}
fn is_unavailable(event: &TelemetryEvent) -> bool {
    matches!(event, TelemetryEvent::SweepUnavailable(_))
}

fn only<T: Clone>(
    events: &[TelemetryEvent],
    pick: impl Fn(&TelemetryEvent) -> Option<T>,
) -> Vec<T> {
    events.iter().filter_map(pick).collect()
}
fn completed(event: &TelemetryEvent) -> Option<SweepCompleted> {
    match event {
        TelemetryEvent::SweepCompleted(done) => Some(*done),
        _ => None,
    }
}
fn unavailable(event: &TelemetryEvent) -> Option<SweepUnavailable> {
    match event {
        TelemetryEvent::SweepUnavailable(gone) => Some(*gone),
        _ => None,
    }
}

/// Project passes record one `sweep_completed` each: the pass the daemon's
/// own cadence ran after the root was registered (no `run --now`), and the
/// explicit `sweep.run` pass. The count is what the pass deleted, the size
/// is one of the fixed ranges, and nothing identifying is in any body. A
/// further stretch of ticks adds no duplicate.
#[test]
fn project_passes_record_one_sweep_completed_each_from_the_cadence_and_from_run() {
    let _serial = coordination::serial();
    let receiver = Receiver::start(200);
    let prepared = SweepDaemon::prepare();
    let home = prepared.home.clone();
    let work = home.join("work");
    fs::create_dir_all(&work).unwrap();
    let work = fs::canonicalize(&work).unwrap();
    stale(&home, &work, "ledger-service", &["target"]);
    let daemon = prepared.wire(&receiver).observed().start();
    let added = daemon.arcctl(&["sweep", "roots", "add", work.to_str().unwrap()]);
    assert!(added.status.success(), "{added:?}");

    // Scheduled: the cadence alone walks the new root and records it.
    let seen = wait_event(
        &receiver,
        &daemon,
        "the scheduled project pass",
        1,
        is_completed,
    );
    assert!(!work.join("ledger-service/target").exists(), "the pass ran");
    let done = only(&seen, completed);
    assert_eq!(
        done,
        [SweepCompleted {
            kind: SweepKind::Project,
            count: 1,
            reclaimed: SizeRange::Under100Mb
        }]
    );

    // Explicit: a second repository, stale output of two kinds, `sweep.run`.
    stale(&home, &work, "ledger-batch", &["target", "build"]);
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "project"]);
    assert_eq!(run["result"]["deleted"], 2, "{run}");
    wait_event(
        &receiver,
        &daemon,
        "the explicit project pass",
        2,
        is_completed,
    );

    // One event per pass outcome: drained, then more ticks, no duplicate.
    wait_queued(&daemon, "everything delivered", |n| n == 0);
    wait_ticks(&daemon, 4);
    wait_queued(&daemon, "still drained", |n| n == 0);
    let all = events_with(&receiver.requests(), &daemon, &forbidden());
    let done = only(&all, completed);
    assert_eq!(done.len(), 2, "one event per pass: {all:?}");
    assert_eq!(done[1].count, 2, "the explicit pass deleted two: {done:?}");
    for done in &done {
        assert_eq!(done.kind, SweepKind::Project);
        assert!(SIZE_RANGES.contains(&done.reclaimed.as_str()));
    }
    assert!(
        only(&all, unavailable).is_empty(),
        "a daemon without ARC_DOCKER_PATH has no Docker error to report: {all:?}"
    );
    // The root registration itself is a derived switch change, nothing else.
    let switches: Vec<_> = all
        .iter()
        .filter_map(|event| match event {
            TelemetryEvent::SwitchChanged(change) => Some((change.key, change.enabled)),
            _ => None,
        })
        .collect();
    assert_eq!(switches, [(Key::SweeperProjectRoots, true)], "{all:?}");
}

/// The Docker stub reports a remote ssh context, then a permission error;
/// it never contacts an engine. `mode` is read on every call.
fn docker_stub(prepared: &SweepDaemon) -> PathBuf {
    let mode = prepared.fixture.root.join("docker-mode");
    fs::write(&mode, "remote").unwrap();
    let script = format!(
        r#"#!/bin/sh
mode=$(/bin/cat "{}")
case "$mode:$1" in
  remote:context) printf '"ssh://build01"\n' ;;
  denied:context) printf '"unix:///var/run/docker.sock"\n' ;;
  denied:version)
    printf '%s\n' 'permission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock' >&2
    exit 1 ;;
  *) exit 1 ;;
esac
"#,
        mode.display()
    );
    let path = prepared.fixture.root.join("bin/docker");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    mode
}

/// `arcctl sweep run --now --kind docker` against an engine that must be
/// unavailable.
fn run_unavailable(daemon: &SweepDaemon) {
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "docker"]);
    assert_eq!(run["result"]["gate"], "docker unavailable", "{run}");
}

/// Everything queued has been posted and `more` further delivery attempts
/// finished, so an event that was going to be recorded would be on the wire.
fn settled(daemon: &SweepDaemon, more: u64) {
    wait_queued(daemon, "everything delivered", |n| n == 0);
    let before = counter(&status(daemon), "attempts");
    wait_status(daemon, "more finished delivery attempts", |s| {
        counter(s, "attempts") >= before + more
    });
}

/// An unavailable Docker engine records one `sweep_unavailable` with its
/// approved reason code per verdict change, from the scheduled check and
/// from `sweep.run` alike: the first cadence tick (remote context), the
/// same verdict found again by an explicit run (nothing), a permission
/// error (new verdict), and the remote context again (a change back). No
/// `sweep_completed` appears and the bodies carry no host, path or stub name.
#[test]
fn an_unavailable_docker_records_one_sweep_unavailable_per_verdict_change() {
    let _serial = coordination::serial();
    let receiver = Receiver::start(200);
    let prepared = SweepDaemon::prepare();
    let mode = docker_stub(&prepared);
    let executable = prepared.fixture.root.join("bin/docker");
    let daemon = prepared
        .wire(&receiver)
        .observed()
        .with_env("ARC_DOCKER_PATH", executable)
        .start();

    // Scheduled: the first cadence tick checks the engine and records it.
    let seen = wait_event(
        &receiver,
        &daemon,
        "the scheduled docker check",
        1,
        is_unavailable,
    );
    assert_eq!(
        only(&seen, unavailable),
        [SweepUnavailable {
            kind: SweepKind::Docker,
            code: UnavailableReason::RemoteContext
        }]
    );
    // Explicit, still remote: the same verdict is not recorded again. The
    // run records before it answers, so after it settled the log is final.
    run_unavailable(&daemon);
    settled(&daemon, 3);
    assert_eq!(
        only(&receiver_events(&receiver, &daemon), unavailable).len(),
        1
    );
    // Explicit, now a permission error: a new verdict.
    fs::write(&mode, "denied").unwrap();
    run_unavailable(&daemon);
    wait_event(
        &receiver,
        &daemon,
        "the permission error",
        2,
        is_unavailable,
    );
    run_unavailable(&daemon);
    // And back to the remote context: a change again.
    fs::write(&mode, "remote").unwrap();
    run_unavailable(&daemon);
    wait_event(
        &receiver,
        &daemon,
        "the remote context again",
        3,
        is_unavailable,
    );

    settled(&daemon, 3);
    let all = receiver_events(&receiver, &daemon);
    let codes: Vec<_> = only(&all, unavailable)
        .iter()
        .map(|gone| (gone.kind, gone.code))
        .collect();
    assert_eq!(
        codes,
        [
            (SweepKind::Docker, UnavailableReason::RemoteContext),
            (SweepKind::Docker, UnavailableReason::PermissionDenied),
            (SweepKind::Docker, UnavailableReason::RemoteContext),
        ],
        "one event per verdict change, oldest first: {all:?}"
    );
    assert!(
        only(&all, completed).is_empty(),
        "nothing was swept: {all:?}"
    );
}

fn receiver_events(receiver: &Receiver, daemon: &SweepDaemon) -> Vec<TelemetryEvent> {
    events_with(&receiver.requests(), daemon, &forbidden())
}

/// A daemon with no `ARC_DOCKER_PATH` has no Docker target: its first
/// cadence tick and an explicit run record neither a `sweep_completed` nor
/// a `sweep_unavailable`, so the queue holds only `app_started`.
#[test]
fn an_unconfigured_docker_records_no_sweep_event() {
    let _serial = coordination::serial();
    let receiver = Receiver::start(200);
    let daemon = wired(&receiver).observed().start();
    receiver.wait_until("app_started", |requests, _, _| !requests.is_empty());
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "docker"]);
    assert_eq!(run["result"]["gate"], "docker unavailable", "{run}");
    settled(&daemon, 3);
    let all = receiver_events(&receiver, &daemon);
    assert!(
        all.iter()
            .all(|event| matches!(event, TelemetryEvent::AppStarted(_))),
        "{all:?}"
    );
}
