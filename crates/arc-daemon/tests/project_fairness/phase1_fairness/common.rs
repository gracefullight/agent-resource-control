use super::super::*;
use std::{fs, time::Duration};

pub(super) fn marker(f: &Fixture, name: &str) -> PathBuf {
    f.root.join(format!("{name}.starts"))
}

pub(super) fn listener(f: &Fixture, name: &str) -> (PathBuf, UnixListener) {
    let path = f.root.join(format!("{name}.control"));
    let listener = UnixListener::bind(&path).unwrap();
    (path, listener)
}

/// Accept one checkpoint connection by polling `listener`. macOS gives the
/// accepted stream the listener's `O_NONBLOCK`, which ignores the read
/// timeout: a stream accepted before the wrapper has written its whole line
/// would report `WouldBlock`. Restore blocking reads, bounded at 60 s.
pub(super) fn accept_checkpoint(listener: &UnixListener, label: &str) -> UnixStream {
    listener.set_nonblocking(true).unwrap();
    let mut accepted = None;
    eventually(label, || {
        match listener.accept() {
            Ok((stream, _)) => accepted = Some(stream),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(error) => panic!("{label} accept: {error}"),
        }
        accepted.is_some()
    });
    let stream = accepted.unwrap();
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream
}

/// One shell exec or direct CLI, with separate files instead of shared pipes.
pub(super) fn spawn(
    f: &Fixture,
    s: &Sandbox,
    project: &Path,
    name: &str,
    operation: &str,
    hook_command: Option<&str>,
    control: Option<&Path>,
) -> Owned {
    let mut cmd = if let Some(hook) = hook_command {
        s.shell(f, project, &format!("exec {hook}"))
    } else {
        let mut command = s.arcctl(f, project);
        command.args(["exec", "--", "cargo", operation]);
        command
    };
    cmd.env("ARC_FIXTURE_MODE", "success")
        .env("ARC_FIXTURE_MARKER", marker(f, name))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fs::File::create(diagnostics(&marker(f, name), name)).unwrap());
    if let Some(control) = control {
        cmd.env("ARC_FIXTURE_CONTROL", control);
    }
    Owned::spawn(&mut cmd).unwrap()
}

pub(super) fn queued(db: &rusqlite::Connection, child: &mut Owned, f: &Fixture, name: &str) {
    wait_queued(db, child, &marker(f, name), name);
    assert_eq!(starts(&marker(f, name)), 0);
}

pub(super) fn running(
    db: &rusqlite::Connection,
    child: &mut Owned,
    listener: &UnixListener,
    f: &Fixture,
    name: &str,
) -> UnixStream {
    let control = accept_running(db, child, listener, &marker(f, name), name);
    assert_eq!(starts(&marker(f, name)), 1);
    control
}

pub(super) fn finish(child: &mut Owned, control: &mut UnixStream, f: &Fixture, name: &str) {
    control.write_all(b"x").unwrap();
    assert!(child.wait(name).unwrap().success());
    assert_eq!(starts(&marker(f, name)), 1);
}

pub(super) fn resources(db: &rusqlite::Connection) {
    let (cpu, memory): (i64,i64) = db.query_row("SELECT COALESCE(SUM(cpu_millis_est),0),COALESCE(SUM(memory_bytes_est),0) FROM permits WHERE state='ACTIVE'", [], |r| Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert!(cpu <= 2000, "active CPU {cpu}");
    assert!(memory <= 4 * 1024 * 1024 * 1024, "active memory {memory}");
}

pub(super) fn released(db: &rusqlite::Connection, ids: &[u32]) {
    eventually("all observed permits released", || {
        ids.iter().all(|pid| {
        db.query_row("SELECT p.state FROM permits p JOIN job_lifecycle l ON l.job_id=p.job_id WHERE l.observer_pid=?1", [pid], |r| r.get::<_,String>(0)).ok().as_deref() == Some("RELEASED")
    })
    });
}

pub(super) fn claude_command(
    f: &Fixture,
    s: &Sandbox,
    project: &Path,
    installed: &str,
    operation: &str,
    unique: &str,
) -> String {
    let mut event = super::hook::claude_event(project, &format!("cargo {operation}"));
    event["tool_use_id"] = serde_json::json!(unique);
    super::hook::Vendor::Claude.returned_command(f, s, project, installed, &event)
}

pub(super) fn cursor_command(
    f: &Fixture,
    s: &Sandbox,
    project: &Path,
    installed: &str,
    operation: &str,
    unique: &str,
) -> String {
    let mut event = super::hook::Vendor::Cursor.recorded();
    event["cwd"] = serde_json::json!(project);
    event["tool_input"]["cwd"] = serde_json::json!(project);
    event["tool_input"]["command"] = serde_json::json!(format!("cargo {operation}"));
    event["tool_use_id"] = serde_json::json!(unique);
    super::hook::Vendor::Cursor.returned_command(f, s, project, installed, &event)
}

/// The negotiated vendor identity recorded for the wrapper `observer`.
pub(super) fn vendor_of(db: &rusqlite::Connection, observer: u32) -> Option<String> {
    db.query_row(
        "SELECT COALESCE(j.vendor,j.vendor_codex) FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id WHERE l.observer_pid=?1",
        [observer],
        |r| r.get(0),
    )
    .unwrap()
}

/// Whether the wrapper `observer` has ever been granted.
pub(super) fn granted(db: &rusqlite::Connection, observer: u32) -> bool {
    db.query_row(
        "SELECT t.granted_at_ms IS NOT NULL FROM traffic_entries t JOIN job_lifecycle l ON l.job_id=t.job_id WHERE l.observer_pid=?1",
        [observer],
        |r| r.get(0),
    )
    .unwrap()
}
