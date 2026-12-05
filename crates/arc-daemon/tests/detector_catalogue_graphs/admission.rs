//! One admission scenario per class Lane B introduces, through built
//! `arcctl exec` and the negotiated catalogue route of a real daemon.
//!
//! A separate job of the same class holds its permit: its offline stub,
//! named for the tool, waits on a control socket while running. The subject
//! invocation, with an offline capture stub of the same name on the
//! temporary PATH, must queue with zero starts. After the holder is
//! released the subject runs exactly once with unchanged arguments, cwd,
//! environment (compared through the shared instrumentation helper, so
//! LLVM_PROFILE_FILE is part of it), streams and exit status, and every
//! permit is released. Every wait is on observed state under a 60 s
//! watchdog; owned children are killed on drop on every exit path.
use crate::harness::Harness;
use crate::journey::{self, eventually, queue_state, starts};
use crate::runtime::{child_watchdog::Owned, instrumentation};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// The capture stub's fixed stdout and stderr and its exit status.
const TOOL_STDOUT: &[u8] = b"hook-stdout\0payload\n";
const TOOL_STDERR: &[u8] = b"child-stderr\n";
const TOOL_EXIT: i32 = 17;
/// Standard input of the subject, including a byte that is not text.
const INPUT: &[u8] = b"stdin\0bytes \xff\n";

/// Accept the holder stub on its control socket and read its identity frame.
fn accept(listener: &UnixListener) -> UnixStream {
    listener.set_nonblocking(true).unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    let (mut stream, _) = loop {
        match listener.accept() {
            Ok(accepted) => break accepted,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < end, "holder stub never reached control");
                thread::sleep(Duration::from_millis(1));
            }
            Err(e) => panic!("{e}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    let timeout = Some(Duration::from_secs(60));
    stream.set_read_timeout(timeout).unwrap();
    stream.set_write_timeout(timeout).unwrap();
    let frame: Value = serde_json::from_slice(&arc_ipc::read_frame(&mut stream).unwrap()).unwrap();
    assert!(frame["pid"].as_u64().is_some(), "{frame}");
    stream
}

/// The job owned by the wrapper process `observer`: class and reason.
fn job_of(db: &rusqlite::Connection, observer: u32) -> (String, String) {
    db.query_row(
        "SELECT j.job_class,l.classification_reason FROM jobs j \
         JOIN job_lifecycle l ON l.job_id=j.id WHERE l.observer_pid=?1",
        [observer],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .unwrap()
}

/// (queued entries, active permits, all permits).
fn permits(db: &rusqlite::Connection) -> (i64, i64, i64) {
    db.query_row(
        "SELECT (SELECT count(*) FROM traffic_entries WHERE state='QUEUED'), \
         (SELECT count(*) FROM permits WHERE state='ACTIVE'), \
         (SELECT count(*) FROM permits)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .unwrap()
}

/// The environment `command` was configured with: exactly what the tool
/// must observe.
fn configured_environment(command: &Command) -> BTreeMap<String, String> {
    let mut expected: BTreeMap<String, String> = command
        .get_envs()
        .filter_map(|(key, value)| {
            Some((
                key.to_str().unwrap().to_owned(),
                value?.to_str().unwrap().to_owned(),
            ))
        })
        .collect();
    instrumentation::include_expected(&mut expected);
    expected
}

fn bytes(value: &Value) -> Vec<u8> {
    serde_json::from_value(value.clone()).unwrap()
}

fn text(value: &Value) -> String {
    String::from_utf8(bytes(value)).unwrap()
}

pub fn scenario(command: &str, class: &str, reason: &str) {
    let _serial = crate::support::serial();
    let h = Harness::start();
    let argv: Vec<&str> = command.split(' ').collect();
    h.stub(argv[0]);
    let db = journey::database(&h.f);

    // The holder: a separate same-class job whose stub blocks on control.
    let control = h.f.root.join("holder-control");
    let listener = UnixListener::bind(&control).unwrap();
    let holder_dir = h.s.project("holder");
    let mut holding = h.s.arcctl(&h.f, &holder_dir);
    holding
        .args(["exec", "--"])
        .args(&argv)
        .env("ARC_FIXTURE_MODE", "success")
        .env("ARC_FIXTURE_CONTROL", &control)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut holder = Owned::spawn(&mut holding).unwrap();
    let mut release = accept(&listener);
    eventually("holder runs under its permit", || {
        assert!(holder.child.try_wait().unwrap().is_none(), "holder exited");
        queue_state(&db, holder.child.id()).as_deref() == Some("RUNNING")
    });
    assert_eq!(
        job_of(&db, holder.child.id()),
        (class.into(), reason.into())
    );
    assert_eq!(permits(&db), (0, 1, 1));

    // The subject: an offline capture stub of the same name.
    let subject_dir = h.s.project("subject");
    let key = h.f.root.join("capture-key");
    fs::write(&key, b"arc-hook-fixture-capture-v1").unwrap();
    let (record, marker) = (
        h.f.root.join("capture-record"),
        h.f.root.join("capture-starts"),
    );
    let (out, err) = (
        h.f.root.join("subject.stdout"),
        h.f.root.join("subject.stderr"),
    );
    let mut running = h.s.arcctl(&h.f, &subject_dir);
    running
        .args(["exec", "--"])
        .args(&argv)
        .env("ARC_FIXTURE_MODE", "hook-capture")
        .env("ARC_HOOK_CAPTURE_KEY", &key)
        .env("ARC_HOOK_CAPTURE_RECORD", &record)
        .env("ARC_HOOK_CAPTURE_MARKER", &marker)
        .env("PRIVATE_ENV", "literal $HOME ' value");
    let expected_environment = configured_environment(&running);
    running
        .stdin(Stdio::piped())
        .stdout(File::create(&out).unwrap())
        .stderr(File::create(&err).unwrap());
    let mut subject = Owned::spawn(&mut running).unwrap();
    // The write end is close-on-exec: no concurrently spawned child keeps it.
    let mut input = subject.child.stdin.take().unwrap();
    input.write_all(INPUT).unwrap();
    drop(input);
    eventually("subject queues behind the held permit", || {
        assert!(
            subject.child.try_wait().unwrap().is_none(),
            "subject exited"
        );
        queue_state(&db, subject.child.id()).as_deref() == Some("QUEUED")
    });
    assert_eq!(starts(&marker), 0, "the queued subject started its tool");
    assert_eq!(
        job_of(&db, subject.child.id()),
        (class.into(), reason.into())
    );
    assert_eq!(permits(&db), (1, 1, 1));
    assert!(holder.child.try_wait().unwrap().is_none());
    assert_eq!(starts(&marker), 0, "the queued subject started its tool");

    // Release the holder; the subject then runs exactly once.
    release.write_all(b"r").unwrap();
    let mut rest = Vec::new();
    release.read_to_end(&mut rest).unwrap();
    assert!(holder.wait("holder exec").unwrap().success());
    let status = subject.wait("subject exec").unwrap();
    assert_eq!(status.code(), Some(TOOL_EXIT));
    assert_eq!(starts(&marker), 1, "the subject ran exactly once");
    let observed: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let args: Vec<Vec<u8>> = observed["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(bytes)
        .collect();
    let expected_args: Vec<Vec<u8>> = argv[1..].iter().map(|a| a.as_bytes().to_vec()).collect();
    assert_eq!(args, expected_args);
    assert!(text(&observed["argv0"]).ends_with(argv[0]), "{observed}");
    assert_eq!(
        Path::new(&text(&observed["cwd"])).canonicalize().unwrap(),
        subject_dir.canonicalize().unwrap()
    );
    assert_eq!(bytes(&observed["stdin"]), INPUT);
    let mut environment: BTreeMap<String, String> = observed["environment"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pair| (text(&pair[0]), text(&pair[1])))
        .collect();
    instrumentation::normalize_actual(&mut environment, &expected_environment);
    assert_eq!(environment, expected_environment);
    assert_eq!(fs::read(&out).unwrap(), TOOL_STDOUT);
    let stderr = fs::read(&err).unwrap();
    assert!(
        stderr.ends_with(TOOL_STDERR),
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(permits(&db), (0, 0, 2), "every permit is released");
    drop(db);
    h.finish();
}
