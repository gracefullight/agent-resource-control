//! A managed job held at its launch barrier through the built `arcctl`, for
//! the real-daemon bridge cases (moved from `mod.rs` unchanged).
use super::{execution, native, RealDaemon};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    os::unix::net::{UnixListener, UnixStream},
    process::{Command, ExitStatus, Stdio},
};

pub struct HeldJob {
    wrapper: native::OwnedChild,
    barrier: Option<UnixStream>,
    pub identity: ProcessIdentity,
    pub wrapper_identity: ProcessIdentity,
    pub handshake: Value,
}

impl HeldJob {
    pub fn launch(case: &RealDaemon, code: u8) -> Self {
        let control = case.fixture.root.join("child.sock");
        let listener = UnixListener::bind(&control).unwrap();
        let mut command = Command::new(case.fixture.binary("arcctl"));
        if case.isolated_environment {
            case.isolate(&mut command);
        }
        command
            .args(["exec", "--"])
            .arg(case.fixture.binary("arc-exec-fixture"))
            .env(arc_core::ARC_SOCKET_PATH, &case.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &case.fixture.database)
            .env(
                "ARC_FIXTURE_MODE",
                if code == 0 { "success" } else { "echo" },
            )
            .env("ARC_FIXTURE_CONTROL", &control)
            .env("ARC_FIXTURE_MARKER", case.fixture.root.join("launches"))
            .env_remove("ARC_TRAFFIC_LINEAGE")
            .env_remove("ARC_FIXTURE_PIPE_ROLE")
            .env_remove("ARC_FIXTURE_HOLD_UNATTACHED")
            .env_remove("ARC_FIXTURE_LAUNCH")
            .env_remove("ARC_FIXTURE_FROZEN_TRAFFIC_V1")
            .current_dir(&case.fixture.root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(fs::File::create(case.evidence.join("execution.stderr")).unwrap());
        case.profile_command(&mut command);
        let wrapper = native::OwnedChild::new(command.spawn().unwrap());
        let wrapper_identity = ProcessIdentity::capture(wrapper.child.id()).unwrap();
        let (barrier, handshake) = execution::accept(&listener);
        let identity: ProcessIdentity =
            serde_json::from_value(handshake["identity"].clone()).unwrap();
        assert_eq!(probe_live(&identity), IdentityStatus::VerifiedMatch);
        assert_eq!(handshake["pid"], identity.pid);
        assert_eq!(handshake["ppid"], wrapper_identity.pid);
        Self {
            wrapper,
            barrier: Some(barrier),
            identity,
            wrapper_identity,
            handshake,
        }
    }

    pub fn release_and_wait(&mut self) -> ExitStatus {
        self.barrier.take().unwrap().write_all(b"x").unwrap();
        execution::wait(&mut self.wrapper.child)
    }
}

impl Drop for HeldJob {
    fn drop(&mut self) {
        if let Some(mut barrier) = self.barrier.take() {
            let _ = barrier.write_all(b"x");
            drop(barrier);
            // On unwind, terminate only the verified fixture generation, then
            // let its wrapper reap it before the wrapper itself is dropped.
            match probe_live(&self.identity) {
                IdentityStatus::VerifiedMatch => {
                    unsafe { libc::kill(self.identity.pid as i32, libc::SIGKILL) };
                    let _ = self.wrapper.child.wait();
                }
                IdentityStatus::Missing | IdentityStatus::Mismatch => {
                    let _ = self.wrapper.child.wait();
                }
                IdentityStatus::Indeterminate => {
                    eprintln!("fixture descendant identity is indeterminate during cleanup");
                }
            }
        }
    }
}
