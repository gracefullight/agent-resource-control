//! Offline CLI journeys against the resident daemon and its SQLite writer.
use crate::{journey, runtime, support};
use rusqlite::Connection;
use serde_json::Value;
use std::{
    io::Write,
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

type Row = (
    i64,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    i64,
);

fn rows(db: &Connection) -> Vec<Row> {
    db.prepare("SELECT rowid,id,severity,event_type,entity_id,payload_redacted_json,created_at FROM audit_events ORDER BY rowid")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
        .unwrap().map(Result::unwrap).collect()
}

fn build(
    f: &runtime::Fixture,
    s: &journey::Sandbox,
    cwd: &Path,
    mode: &str,
    marker: &Path,
) -> Command {
    let mut command = s.arcctl(f, cwd);
    command
        .args(["exec", "--", "cargo", "build"])
        .env("ARC_FIXTURE_MODE", mode)
        .env("ARC_FIXTURE_MARKER", marker)
        .env("PRIVATE_ENV", "private-env-audit-sentinel")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn job_of(db: &Connection, pid: u32) -> String {
    db.query_row(
        "SELECT job_id FROM job_lifecycle WHERE observer_pid=?1",
        [pid],
        |r| r.get(0),
    )
    .unwrap()
}

fn events_for<'a>(all: &'a [Row], id: &str) -> Vec<&'a Row> {
    all.iter()
        .filter(|row| row.4.as_deref() == Some(id) && row.3.starts_with("job."))
        .collect()
}

fn accept(listener: &UnixListener) -> UnixStream {
    listener.set_nonblocking(true).unwrap();
    let mut stream = None;
    journey::eventually("held child reached its barrier", || {
        match listener.accept() {
            Ok((s, _)) => {
                stream = Some(s);
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => false,
            Err(e) => panic!("barrier accept: {e}"),
        }
    });
    let mut stream = stream.unwrap();
    // macOS hands the accepted stream the listener's O_NONBLOCK, which would
    // make the read timeout inert and fail a not-yet-written frame at once.
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let _: Value = serde_json::from_slice(&arc_ipc::read_frame(&mut stream).unwrap()).unwrap();
    stream
}

#[test]
fn job_classified_queued_admitted_completed_and_failed_follow_real_cli_transitions() {
    let _serial = support::serial();
    let f = runtime::Fixture::new();
    let s = journey::Sandbox::provisioned(&f);
    s.stub("cargo");
    let project = s.project("private-project-audit-sentinel");
    let mut daemon = f.spawn_isolated("");
    let db = journey::database(&f);

    let mut classify = s.arcctl(&f, &project);
    classify.args([
        "classify",
        "--json",
        "cargo build -- private-command-audit-sentinel",
    ]);
    let output = runtime::child_watchdog::output(&mut classify, "classification CLI").unwrap();
    assert!(output.status.success(), "{output:?}");
    let classified: Value = serde_json::from_slice(&output.stdout).unwrap();
    let first = rows(&db);
    let classification = first
        .iter()
        .find(|row| row.3 == "job.classified")
        .expect("classification event");
    assert!(classification.4.is_none());
    let payload: Value = serde_json::from_str(classification.5.as_deref().unwrap()).unwrap();
    assert_eq!(payload["classification"], classified);
    assert!(matches!(
        payload["operation"].as_str(),
        Some("job.classify" | "job.classify.locality.v1" | "job.classify.container.v1")
    ));

    let control_path = f.root.join("hold");
    let listener = UnixListener::bind(&control_path).unwrap();
    let held_marker = f.root.join("held-marker");
    let mut held_command = build(&f, &s, &project, "success", &held_marker);
    held_command.env("ARC_FIXTURE_CONTROL", &control_path);
    let mut held = runtime::child_watchdog::Owned::spawn(&mut held_command).unwrap();
    let mut release = accept(&listener);
    journey::eventually("holder attached", || {
        journey::queue_state(&db, held.child.id()).as_deref() == Some("RUNNING")
    });
    let held_id = job_of(&db, held.child.id());
    let failed_marker = f.root.join("failed-marker");
    let mut failed = runtime::child_watchdog::Owned::spawn(&mut build(
        &f,
        &s,
        &project,
        "failure",
        &failed_marker,
    ))
    .unwrap();
    journey::eventually("second job queued", || {
        assert!(
            failed.child.try_wait().unwrap().is_none(),
            "waiter exited before queue observation"
        );
        journey::queue_state(&db, failed.child.id()).as_deref() == Some("QUEUED")
    });
    let failed_id = job_of(&db, failed.child.id());
    assert!(!failed_marker.exists(), "queued child must not start");
    let before = rows(&db);
    let held_events = events_for(&before, &held_id);
    assert_eq!(
        held_events
            .iter()
            .map(|row| row.3.as_str())
            .collect::<Vec<_>>(),
        ["job.classified", "job.queued", "job.admitted"]
    );
    let failed_events = events_for(&before, &failed_id);
    assert_eq!(
        failed_events
            .iter()
            .map(|row| row.3.as_str())
            .collect::<Vec<_>>(),
        ["job.classified", "job.queued"]
    );
    assert!(classification.0 < held_events[0].0 && held_events[0].0 < failed_events[0].0);
    release.write_all(b"x").unwrap();
    assert!(held.wait("successful CLI").unwrap().success());
    assert_eq!(failed.wait("failed CLI").unwrap().code(), Some(17));
    journey::eventually("terminal events committed", || {
        let all = rows(&db);
        events_for(&all, &held_id).len() == 4 && events_for(&all, &failed_id).len() == 4
    });
    let after = rows(&db);
    assert_eq!(&after[..before.len()], before.as_slice());
    for (id, terminal, code) in [
        (&held_id, "job.completed", 0),
        (&failed_id, "job.failed", 17),
    ] {
        let events = events_for(&after, id);
        assert_eq!(
            events.iter().map(|row| row.3.as_str()).collect::<Vec<_>>(),
            ["job.classified", "job.queued", "job.admitted", terminal]
        );
        let (queued, granted, finished, state, exit): (i64, i64, i64, String, i64) = db.query_row(
            "SELECT t.queued_at_ms,t.granted_at_ms,j.finished_at,j.state,j.exit_code FROM traffic_entries t JOIN jobs j ON j.id=t.job_id WHERE t.job_id=?1",
            [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).unwrap();
        assert_eq!(
            (events[1].6, events[2].6, events[3].6),
            (queued, granted, finished)
        );
        assert_eq!(exit, code);
        assert_eq!(state, if code == 0 { "SUCCEEDED" } else { "FAILED" });
        let terminal_payload: Value =
            serde_json::from_str(events[3].5.as_deref().unwrap()).unwrap();
        assert_eq!(
            terminal_payload,
            serde_json::json!({"outcome":{"kind":"EXITED","code":code}})
        );
        let stored: (String, String, String, String) = db.query_row(
            "SELECT j.job_class,j.locality,l.classification_reason,l.classification_uncertainty FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id WHERE j.id=?1",
            [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
        let job_classification: Value =
            serde_json::from_str(events[0].5.as_deref().unwrap()).unwrap();
        assert_eq!(
            job_classification,
            serde_json::json!({"classification":{
                "classification": stored.0, "locality": stored.1, "reason": stored.2, "uncertainty": stored.3
            }})
        );
        assert_eq!(events[0].6, queued);
        assert!(events
            .windows(2)
            .all(|pair| pair[0].0 < pair[1].0 && pair[0].6 <= pair[1].6));
    }
    let serialized = format!("{after:?}");
    for secret in [
        "private-project-audit-sentinel",
        "private-command-audit-sentinel",
        "private-env-audit-sentinel",
    ] {
        assert!(!serialized.contains(secret), "audit leaked {secret}");
    }
    drop(db);
    daemon.stop(libc::SIGTERM);
    let mut restart_command = f.isolated_command("");
    restart_command.env("ARC_RUNTIME_REPORT", f.root.join("runtime-restart.json"));
    let mut restarted = runtime::OwnedChild::new(restart_command.spawn().unwrap());
    f.wait_for(&mut restarted, "arc-daemon ready.");
    let mut more = s.arcctl(&f, &project);
    more.args(["classify", "--json", "cargo test"]);
    assert!(
        runtime::child_watchdog::output(&mut more, "post-restart classification")
            .unwrap()
            .status
            .success()
    );
    let db = journey::database(&f);
    let final_rows = rows(&db);
    assert_eq!(
        &final_rows[..after.len()],
        after.as_slice(),
        "prior records changed across restart"
    );
    assert!(final_rows.len() > after.len());
    drop(db);
    restarted.stop(libc::SIGTERM);
}

/// A byte-for-byte local relay changes the kernel peer, never the CLI request.
struct Relay {
    stop: Arc<AtomicBool>,
    operations: Arc<Mutex<Vec<String>>>,
    thread: Option<JoinHandle<()>>,
}
impl Relay {
    fn start(path: &Path, daemon: PathBuf) -> Self {
        let listener = UnixListener::bind(path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let operations = Arc::new(Mutex::new(Vec::new()));
        let (stopping, seen) = (stop.clone(), operations.clone());
        let thread = thread::spawn(move || {
            while !stopping.load(Ordering::Acquire) {
                let (mut client, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("relay accept: {e}"),
                };
                let Ok(mut server) = UnixStream::connect(&daemon) else {
                    continue;
                };
                // The accepted client inherits the listener's O_NONBLOCK.
                client.set_nonblocking(false).unwrap();
                for stream in [&client, &server] {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    stream
                        .set_write_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                }
                while let Ok(frame) = arc_ipc::read_frame(&mut client) {
                    if let Ok(request) = arc_ipc::Request::decode(&frame) {
                        seen.lock().unwrap().push(request.operation);
                    }
                    if arc_ipc::write_frame(&mut server, &frame).is_err() {
                        break;
                    }
                    let Ok(reply) = arc_ipc::read_frame(&mut server) else {
                        break;
                    };
                    if arc_ipc::write_frame(&mut client, &reply).is_err() {
                        break;
                    }
                }
            }
        });
        Self {
            stop,
            operations,
            thread: Some(thread),
        }
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let result = self.thread.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

#[test]
fn security_denied_for_real_cli_relay_without_observer_proof() {
    let _serial = support::serial();
    let f = runtime::Fixture::new();
    let s = journey::Sandbox::provisioned(&f);
    s.stub("unclassified-tool");
    let project = s.project("security-private-sentinel");
    let mut daemon = f.spawn_isolated("");
    let relay_path = f.root.join("relay.sock");
    let relay = Relay::start(&relay_path, f.socket.clone());
    let marker = f.root.join("must-not-start");
    let mut command = s.arcctl(&f, &project);
    command
        .args(["exec", "--", "unclassified-tool"])
        .env(arc_core::ARC_SOCKET_PATH, &relay_path)
        .env("TMPDIR", f.root.join("missing-proof-parent"))
        .env("ARC_FIXTURE_MODE", "success")
        .env("ARC_FIXTURE_MARKER", &marker)
        .env("PRIVATE_ENV", "security-env-audit-sentinel");
    let output = runtime::child_watchdog::output(&mut command, "denied relayed CLI").unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("ARC rejected execution"),
        "{output:?}"
    );
    assert!(!marker.exists(), "denied CLI started a child");
    assert!(relay
        .operations
        .lock()
        .unwrap()
        .iter()
        .any(|op| op == "job.start"));
    let db = journey::database(&f);
    let all = rows(&db);
    let denied: Vec<_> = all
        .iter()
        .filter(|row| row.3 == "security.denied")
        .collect();
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0].2, "WARN");
    assert!(denied[0].4.is_none());
    let payload: Value = serde_json::from_str(denied[0].5.as_deref().unwrap()).unwrap();
    assert_eq!(
        payload,
        serde_json::json!({"operation":"job.start", "peer_pid":std::process::id()})
    );
    let count: i64 = db
        .query_row("SELECT count(*) FROM job_lifecycle", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0, "rejected request persisted a job");
    for secret in [
        "security-private-sentinel",
        "security-env-audit-sentinel",
        "unclassified-tool",
    ] {
        assert!(!format!("{denied:?}").contains(secret));
    }
    drop(db);
    drop(relay);
    daemon.stop(libc::SIGTERM);
}
