//! R-016 item 3, client side (contract D5): built `arcctl hooks run
//! <vendor>` declares the `adapter` role and `hook-exec --arc-vendor`
//! declares `hook_exec`, as the first frame of every authenticated
//! connection, and only to the daemon that holds the `client.identity.v1`
//! advertisement and is the connected peer. Without that advertisement (a
//! protocol-1 or older daemon) the same runs send exactly today's frames.
//! The daemon here is a fake socket owned by this test process, which holds
//! the advertisement locks, records every frame and answers `declare` with
//! the documented reply and everything else as unsupported.
use super::{child_watchdog, instrumentation};
use arc_ipc::{client::identity, plugins::switch, Request, Response};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
};

/// Each connection's request frames, keyed by accept order.
type Connections = Arc<Mutex<Vec<(usize, Vec<Request>)>>>;
/// Ends a frame capture; never sent by arcctl.
const PROBE: &str = "fixture.probe";

/// A same-user socket that records each connection's request frames.
struct FakeDaemon {
    root: PathBuf,
    socket: PathBuf,
    connections: Connections,
    servers: Arc<Mutex<Vec<JoinHandle<()>>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    _locks: Vec<File>,
}

/// Hold a POSIX write lock on `name` beside the socket, as the daemon does.
fn advertise(root: &Path, name: &str) -> File {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(root.join(name))
        .unwrap();
    // SAFETY: an all-zero flock is valid and the descriptor is open.
    let locked = unsafe {
        let mut lock: libc::flock = std::mem::zeroed();
        lock.l_type = libc::F_WRLCK as _;
        lock.l_whence = libc::SEEK_SET as _;
        libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &lock)
    };
    assert_eq!(locked, 0, "advertise {name}");
    file
}

/// Answer one connection until its client closes it.
fn serve(index: usize, stream: UnixStream, connections: &Connections) {
    // macOS refuses the option (EINVAL) once the peer has already closed;
    // the reads below then return its buffered frames and EOF at once.
    let _ = stream.set_read_timeout(Some(child_watchdog::WATCHDOG));
    let mut frames = Vec::new();
    let mut reader = &stream;
    while let Ok(request) = arc_ipc::read_message::<_, Request>(&mut reader) {
        let response = if request.operation == identity::OPERATION_DECLARE {
            Response::ok(&request.request_id, request.payload.clone())
        } else {
            Response::error(&request.request_id, arc_ipc::ERROR_UNSUPPORTED_CAPABILITY)
        };
        frames.push(request);
        if arc_ipc::write_response(&mut &stream, &response).is_err() {
            break;
        }
    }
    connections.lock().unwrap().push((index, frames));
}

impl FakeDaemon {
    fn start(advertisements: &[&str]) -> Self {
        // A short owned directory: the socket path fits `sun_path`.
        let root = PathBuf::from("/tmp").join(format!(
            "arc-trust-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let socket = root.join("arc.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let locks = advertisements
            .iter()
            .map(|name| advertise(&root, name))
            .collect();
        let connections = Connections::default();
        let servers = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (connections, servers, stop) = (connections.clone(), servers.clone(), stop.clone());
            thread::spawn(move || {
                for (index, stream) in listener.incoming().enumerate() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    if let Ok(stream) = stream {
                        let connections = connections.clone();
                        let server = thread::spawn(move || serve(index, stream, &connections));
                        servers.lock().unwrap().push(server);
                    }
                }
            })
        };
        Self {
            root,
            socket,
            connections,
            servers,
            stop,
            thread: Some(thread),
            _locks: locks,
        }
    }

    /// Built `arcctl` against this socket with a cleared environment.
    fn arcctl(&self, args: &[&str]) -> Command {
        let (home, bin) = (self.root.join("home"), self.root.join("bin"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .args(args)
            .env_clear()
            .env("HOME", &home)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env(arc_core::ARC_SOCKET_PATH, &self.socket)
            .env(arc_core::ARC_DB_PATH, self.root.join("absent.sqlite3"))
            .current_dir(&home)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        command
    }

    /// Every connection made before this call, in accept order. A probe
    /// connection accepted after all of them marks the end; every earlier
    /// connection is then joined, which ends once its client closed it.
    fn finished(&self) -> Vec<Vec<Request>> {
        let mut probe = UnixStream::connect(&self.socket).unwrap();
        arc_ipc::write_message(&mut probe, &Request::new("probe", PROBE)).unwrap();
        drop(probe);
        let deadline = std::time::Instant::now() + child_watchdog::WATCHDOG;
        let probe_index = loop {
            let recorded = self.connections.lock().unwrap().clone();
            if let Some((index, _)) = recorded
                .iter()
                .find(|(_, frames)| frames.first().is_some_and(|r| r.operation == PROBE))
            {
                break *index;
            }
            assert!(std::time::Instant::now() < deadline, "probe never served");
            thread::yield_now();
        };
        for server in self.servers.lock().unwrap().drain(..) {
            server.join().unwrap();
        }
        let mut recorded = self.connections.lock().unwrap().clone();
        recorded.retain(|(index, _)| *index < probe_index);
        recorded.sort_by_key(|(index, _)| *index);
        recorded.into_iter().map(|(_, frames)| frames).collect()
    }
}

impl Drop for FakeDaemon {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = UnixStream::connect(&self.socket);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let servers = std::mem::take(&mut *self.servers.lock().unwrap_or_else(|e| e.into_inner()));
        for server in servers {
            let _ = server.join();
        }
        if !thread::panicking() {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }
}

/// Run one arcctl command to completion with `stdin`; return the frames of
/// every connection it made.
fn frames(advertisements: &[&str], args: &[&str], stdin: &[u8]) -> Vec<Vec<Request>> {
    let daemon = FakeDaemon::start(advertisements);
    let bin = daemon.root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let cargo = bin.join("cargo");
    fs::write(&cargo, b"#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = daemon.arcctl(args);
    command.stdin(Stdio::piped());
    let mut child = child_watchdog::Owned::spawn(&mut command).unwrap();
    child.child.stdin.take().unwrap().write_all(stdin).unwrap();
    child.wait("arcctl").unwrap();
    daemon.finished()
}

fn operations(connection: &[Request]) -> Vec<&str> {
    connection.iter().map(|r| r.operation.as_str()).collect()
}

fn assert_declares(connections: &[Vec<Request>], role: Value) {
    assert!(!connections.is_empty(), "no connection was made");
    for connection in connections {
        let first = &connection[0];
        assert_eq!(first.operation, identity::OPERATION_DECLARE);
        assert_eq!(first.payload, json!({ "role": role }));
        assert_eq!(first.protocol_version, arc_ipc::PROTOCOL_VERSION);
        assert!(
            !operations(&connection[1..]).contains(&identity::OPERATION_DECLARE),
            "declared twice: {:?}",
            operations(connection)
        );
    }
}

fn assert_never_declares(connections: &[Vec<Request>]) {
    for connection in connections {
        assert!(
            !operations(connection).contains(&identity::OPERATION_DECLARE),
            "{:?}",
            operations(connection)
        );
    }
}

/// Built `arcctl hooks run cursor` reads its switch through one
/// authenticated connection. To an advertising daemon it first declares
/// `adapter`/`cursor`, then sends the same switch read it sends a daemon
/// without the advertisement, whose frames contain no declaration.
#[test]
fn r_016_operations_built_hook_declares_its_adapter_role_only_when_advertised() {
    let event = include_bytes!("../fixtures/agent_hooks/cursor-pre-tool-use.json");
    let args = ["hooks", "run", "cursor"];
    let advertised = frames(
        &[switch::ADVERTISEMENT, identity::ADVERTISEMENT],
        &args,
        event,
    );
    let today = frames(&[switch::ADVERTISEMENT], &args, event);
    assert_declares(&advertised, json!({"role": "adapter", "vendor": "cursor"}));
    assert_never_declares(&today);
    assert_eq!(operations(&today[0]), [switch::OPERATION_GET]);
    assert_eq!(operations(&advertised[0][1..]), [switch::OPERATION_GET]);
    let value = |request: &Request| serde_json::to_value(request).unwrap();
    assert_eq!(value(&advertised[0][1]), value(&today[0][0]));
}

/// Built `arcctl hook-exec --arc-vendor codex` declares `hook_exec`/`codex`
/// first on every connection to an advertising daemon and never to one
/// without the advertisement; an older install's `hook-exec` without
/// `--arc-vendor` stays undeclared, a trusted CLI.
#[test]
fn r_016_operations_built_hook_exec_declares_its_role_only_when_advertised() {
    let routed = ["hook-exec", "--arc-vendor", "codex", "--", "cargo", "build"];
    let older = ["hook-exec", "--", "cargo", "build"];
    let advertised = frames(&[identity::ADVERTISEMENT], &routed, b"");
    assert_declares(&advertised, json!({"role": "hook_exec", "vendor": "codex"}));
    assert_never_declares(&frames(&[], &routed, b""));
    assert_never_declares(&frames(&[identity::ADVERTISEMENT], &older, b""));
}
