//! NFR-027 item 2 (Phase 4 traffic polish, Lane C): a slow GUI event
//! subscriber never stalls the scheduler's admissions.
//!
//! A real daemon runs with its production limits. Stalled subscribers keep
//! sending requests on their own connections and never read a reply, so the
//! daemon's reply write blocks and the subscriber's send buffer fills
//! (`WouldBlock` is observed). While they stall, a separate built `arcctl
//! exec` Build is granted and its child runs and exits 0. Every stalled
//! connection is closed by the daemon's write limit (POLLHUP is observed;
//! nothing waits on it any longer), counted in `write_timeouts`, and
//! audited as one `ipc.connection.closed` row with reason
//! `stalled_connection_closed`.
use crate::runtime::{self, instrumentation, Fixture};
use std::{
    fs,
    io::{ErrorKind, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{OpenOptionsExt, PermissionsExt},
            net::UnixStream,
        },
    },
    path::Path,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const WATCHDOG: Duration = Duration::from_secs(60);
const PEERS: usize = 2;

/// One stalled connection: when its send buffer was observed full and when
/// the daemon closed it.
#[derive(Clone, Copy, Debug)]
struct Stall {
    filled: Instant,
    closed: Option<Instant>,
}

fn frame(request: &arc_ipc::Request) -> Vec<u8> {
    let body = serde_json::to_vec(request).unwrap();
    let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
    bytes.extend(body);
    bytes
}

fn set_buffer(stream: &UnixStream, option: libc::c_int) {
    let size: libc::c_int = 1024;
    let set = unsafe {
        libc::setsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            option,
            &size as *const _ as *const libc::c_void,
            std::mem::size_of_val(&size) as libc::socklen_t,
        )
    };
    assert_eq!(set, 0);
}

/// Send requests and never read until the send buffer is full; then wait,
/// still unread, until the daemon closes the connection.
fn stall_once(socket: &Path, log: &Mutex<Vec<Stall>>) {
    let mut peer = runtime::connect(socket);
    set_buffer(&peer, libc::SO_RCVBUF);
    set_buffer(&peer, libc::SO_SNDBUF);
    // A reply far larger than the unread receive buffer blocks the daemon.
    let first = frame(&arc_ipc::Request::new(
        "x".repeat(512 * 1024),
        arc_ipc::OPERATION_HELLO,
    ));
    peer.write_all(&first).unwrap();
    peer.set_nonblocking(true).unwrap();
    let more = frame(&arc_ipc::Request::new(
        "y".repeat(8 * 1024),
        arc_ipc::OPERATION_HELLO,
    ));
    let started = Instant::now();
    let index = loop {
        match peer.write(&more) {
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                let mut log = log.lock().unwrap();
                log.push(Stall {
                    filled: Instant::now(),
                    closed: None,
                });
                break log.len() - 1;
            }
            Err(error) => panic!("closed before its send buffer filled: {error}"),
        }
        assert!(started.elapsed() < WATCHDOG, "send buffer never filled");
    };
    loop {
        let mut poll = libc::pollfd {
            fd: peer.as_raw_fd(),
            events: libc::POLLHUP,
            revents: 0,
        };
        assert!(unsafe { libc::poll(&mut poll, 1, 10) } >= 0);
        if poll.revents & libc::POLLHUP != 0 {
            break;
        }
        assert!(started.elapsed() < WATCHDOG, "stalled socket not closed");
    }
    log.lock().unwrap()[index].closed = Some(Instant::now());
}

/// Subscribers that stall one connection after another until stopped.
struct Subscribers {
    stop: Arc<AtomicBool>,
    log: Arc<Mutex<Vec<Stall>>>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Subscribers {
    fn start(socket: &Path) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let log = Arc::new(Mutex::new(Vec::new()));
        let threads = (0..PEERS)
            .map(|_| {
                let (stop, log, socket) = (stop.clone(), log.clone(), socket.to_owned());
                thread::spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        stall_once(&socket, &log);
                    }
                })
            })
            .collect();
        Self { stop, log, threads }
    }

    fn snapshot(&self) -> Vec<Stall> {
        self.log.lock().unwrap().clone()
    }

    /// Stop after the current stalls; every one is observed closed.
    fn finish(mut self) -> Vec<Stall> {
        self.stop.store(true, Ordering::SeqCst);
        for thread in self.threads.drain(..) {
            thread.join().unwrap();
        }
        self.snapshot()
    }
}

impl Drop for Subscribers {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn wait_until(label: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < WATCHDOG, "{label}");
        // Poll interval of an observed condition, never a synchronization.
        thread::sleep(Duration::from_millis(2));
    }
}

fn read_only(path: &Path) -> rusqlite::Connection {
    let connection =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    connection.busy_timeout(Duration::from_secs(10)).unwrap();
    connection
}

#[test]
fn stalled_subscriber_never_stalls_a_build_admission_and_is_closed_and_audited() {
    let _serial = crate::support::serial();
    let fixture = Fixture::new();
    // Production limits (an empty profile): the 500 ms reply write limit.
    let mut daemon = fixture.spawn_isolated("");
    let subscribers = Subscribers::start(&fixture.socket);
    wait_until("no subscriber stalled", || {
        subscribers.snapshot().iter().any(|s| s.closed.is_none())
    });

    // A Build through the user's path: built arcctl exec, the real daemon.
    let bin = fixture.root.join("bin");
    let project = fixture.root.join("project");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&project).unwrap();
    let (started, release) = (fixture.root.join("started"), fixture.root.join("release"));
    let fifo = std::ffi::CString::new(release.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let cargo = bin.join("cargo");
    fs::write(
        &cargo,
        "#!/bin/sh\n: > \"$STALL_STARTED\" || exit 125\nread line < \"$STALL_RELEASE\"\nexit 0\n",
    )
    .unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o700)).unwrap();
    let mut command = Command::new(fixture.binary("arcctl"));
    command
        .args(["exec", "--", "cargo", "build"])
        .current_dir(&project)
        .env_clear()
        .env("HOME", fixture.root.join("daemon-home"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env(arc_core::ARC_SOCKET_PATH, &fixture.socket)
        .env(arc_core::ARC_DB_PATH, &fixture.database)
        .env("STALL_STARTED", &started)
        .env("STALL_RELEASE", &release)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    instrumentation::forward(&mut command);
    let requested = Instant::now();
    let mut exec = runtime::OwnedChild::new(command.spawn().unwrap());
    wait_until("the Build was not granted and started", || started.exists());
    let running = Instant::now();
    // Release the running child through its FIFO (a reader is attached).
    let mut writer = None;
    wait_until("the Build child is not reading its release", || {
        writer = fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&release)
            .ok();
        writer.is_some()
    });
    writer.unwrap().write_all(b"go\n").unwrap();
    let output = exec.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");

    let stalls = subscribers.finish();
    assert!(!stalls.is_empty());
    assert!(stalls.iter().all(|s| s.closed.is_some()), "{stalls:?}");
    // A subscriber was stalled (its send buffer full, not yet closed) while
    // the Build was requested, granted and started.
    assert!(
        stalls
            .iter()
            .any(|s| s.filled < running && s.closed.is_some_and(|closed| closed > requested)),
        "no stall overlapped the admission: {stalls:?}"
    );
    let database = read_only(&fixture.database);
    let job: (String, String, Option<i64>, Option<i64>) = database
        .query_row(
            "SELECT job_class,state,started_at,exit_code FROM jobs",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(job.0, "BUILD", "{job:?}");
    assert!(job.2.is_some(), "{job:?}");
    assert_eq!(job.3, Some(0), "{job:?}");
    let audits = |database: &rusqlite::Connection| -> Vec<serde_json::Value> {
        database
            .prepare(
                "SELECT entity_id,payload_redacted_json FROM audit_events
                 WHERE event_type='ipc.connection.closed' ORDER BY rowid",
            )
            .unwrap()
            .query_map([], |row| {
                let payload: String = row.get(1)?;
                Ok(serde_json::json!({
                    "entity": row.get::<_, String>(0)?,
                    "payload": serde_json::from_str::<serde_json::Value>(&payload).unwrap(),
                }))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    wait_until("stalled connections not audited", || {
        audits(&database).len() >= stalls.len()
    });
    let rows = audits(&database);
    drop(database);
    daemon.stop(libc::SIGTERM);
    let report = fixture.report();
    assert_eq!(
        report["metrics"]["write_timeouts"],
        stalls.len(),
        "{report}"
    );
    assert_eq!(rows.len(), stalls.len(), "{rows:?}");
    for row in &rows {
        assert_eq!(row["entity"], "ipc");
        assert_eq!(row["payload"]["reason"], "stalled_connection_closed");
        assert_eq!(row["payload"]["limit"], "write_timeout");
    }
}
