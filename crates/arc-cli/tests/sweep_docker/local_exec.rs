//! The user's path for a Docker CLI call: the built `arcctl exec -- docker
//! ...` against the daemon's socket with an explicit PATH (the offline stub
//! is the only docker) and `DOCKER_HOST` naming the engine. macOS only: a
//! local engine is proven by the listener inventory the Phase 2 fixture
//! injects through `DYLD_INSERT_LIBRARIES`; no other platform has one.
#![allow(dead_code)] // Each target uses the subset it needs.
use crate::{child_watchdog, instrumentation, sweep_daemon::SweepDaemon};
use std::{
    fs,
    os::unix::net::UnixListener,
    process::{Command, Output, Stdio},
};

const INVENTORY: &str = include_str!(
    "../../../arc-daemon/tests/managed_exec/capture_integration/closing_locality/docker_controls/socket_inventory.c"
);

/// A fixture socket and the library that makes the process inventory name a
/// local `dockerd` as its one listener. Nothing connects to the socket.
pub struct Local {
    _listener: UnixListener,
    pub host: String,
    proof: Vec<(&'static str, String)>,
}

pub fn local_engine(daemon: &SweepDaemon) -> Local {
    let root = &daemon.fixture.root;
    let source = root.join("socket-inventory.c");
    let library = root.join("socket-inventory.dylib");
    fs::write(&source, INVENTORY).unwrap();
    let mut compiler = Command::new("/usr/bin/cc");
    compiler
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", "/usr/bin:/bin")
        .args(["-dynamiclib", "-o"])
        .arg(&library)
        .arg(&source);
    instrumentation::forward(&mut compiler);
    let built = child_watchdog::output(&mut compiler, "socket inventory compiler").unwrap();
    assert!(built.status.success(), "{built:?}");
    let socket = root.join("local-docker.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let socket = socket.to_str().unwrap().to_owned();
    Local {
        _listener: listener,
        host: format!("unix://{socket}"),
        proof: vec![
            (
                "DYLD_INSERT_LIBRARIES",
                library.to_str().unwrap().to_owned(),
            ),
            ("ARC_TEST_DOCKER_SOCKET", socket),
            ("ARC_TEST_DOCKER_LISTENER", "dockerd".into()),
        ],
    }
}

/// `arcctl exec -- <argv>` with `DOCKER_HOST` naming the fixture socket;
/// with `proven` the listener inventory proves it a local engine. The run
/// must succeed.
pub fn exec(daemon: &SweepDaemon, local: &Local, proven: bool, argv: &[&str]) -> Output {
    let proof = proven.then_some(local);
    let output = exec_host(daemon, &local.host, proof, argv);
    assert!(output.status.success(), "{argv:?}: {output:?}");
    output
}

/// `arcctl exec -- <argv>` with `DOCKER_HOST=<host>` and, when given, the
/// local-engine proof of `proof`.
pub fn exec_host(daemon: &SweepDaemon, host: &str, proof: Option<&Local>, argv: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
    command
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", &daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
        .env(arc_core::ARC_DB_PATH, &daemon.fixture.database)
        .env("DOCKER_HOST", host)
        .current_dir(&daemon.home)
        .args(["exec", "--"])
        .args(argv)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(local) = proof {
        for (key, value) in &local.proof {
            command.env(key, value);
        }
    }
    instrumentation::forward(&mut command);
    child_watchdog::output(&mut command, "arcctl exec docker").unwrap()
}
