//! A real resident daemon and the built `arcctl` for the plugins targets.
//!
//! Every process gets a cleared environment, the fixture's temporary HOME,
//! an explicit PATH, explicit socket/database paths and LLVM_PROFILE_FILE
//! through the shared instrumentation helper. The daemon and its fixture
//! directory are removed on drop on every exit path. Callers hold
//! `coordination::serial()` until the daemon is reaped.
#![allow(dead_code)] // Each target uses the subset it needs.
use crate::{child_watchdog, instrumentation, native};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

/// The resident daemon built beside the test binary's target directory.
pub fn daemon_binary() -> PathBuf {
    let binary = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("arc-daemon");
    assert!(
        binary.is_file(),
        "missing {}: with the same CARGO_TARGET_DIR, build it with cargo build -p arc-daemon",
        binary.display()
    );
    binary
}

pub struct Daemon {
    pub process: Option<native::OwnedChild>,
    pub fixture: native::Fixture,
    pub home: PathBuf,
    /// The explicit PATH every process of this fixture receives.
    pub path: OsString,
}

impl Daemon {
    /// A daemon whose HOME is a fresh fixture directory and whose PATH is
    /// one empty fixture directory followed by the system tool directories.
    pub fn start() -> Self {
        let fixture = native::Fixture::with_binary(daemon_binary());
        let home = fixture.root.join("home");
        let bin = fixture.root.join("bin");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let mut path = bin.into_os_string();
        path.push(":/usr/bin:/bin");
        let mut daemon = Self {
            process: None,
            fixture,
            home,
            path,
        };
        let mut command = daemon.daemon_command();
        let mut process = native::OwnedChild::new(command.spawn().unwrap());
        daemon.fixture.wait_for(&mut process, "arc-daemon ready.");
        daemon.process = Some(process);
        daemon
    }

    /// The production daemon with only fixture configuration.
    pub fn daemon_command(&self) -> Command {
        self.daemon_command_for(&self.fixture)
    }

    /// Another daemon for the same user, HOME and PATH, with `other`'s own
    /// socket, database and log files (a contender for the instance lock).
    pub fn daemon_command_for(&self, other: &native::Fixture) -> Command {
        let mut command = other.command();
        command.env_clear();
        other.configure(&mut command);
        command
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("PATH", &self.path)
            // An absent fixture path: no host `/etc` or `/Library` file is read.
            .env("ARC_PLUGINS_SYSTEM_ROOT", self.fixture.root.join("system"));
        instrumentation::forward(&mut command);
        command
    }

    /// Built `arcctl` with the same isolated environment, run in `cwd`.
    pub fn arcctl(&self, cwd: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", &self.path)
            .env(arc_core::ARC_SOCKET_PATH, &self.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &self.fixture.database)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        command
    }

    /// Run with the shared diagnostic watchdog (at least 60 s).
    pub fn output(&self, command: &mut Command, label: &str) -> Output {
        child_watchdog::output(command, label).unwrap()
    }

    /// Stop the daemon with SIGTERM and wait for its observed exit.
    pub fn stop(&mut self) {
        if let Some(mut process) = self.process.take() {
            process.stop(libc::SIGTERM);
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop();
    }
}
