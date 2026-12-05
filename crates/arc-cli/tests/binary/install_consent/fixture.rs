//! Shared fixtures for the Lane B consent and transaction cases: the three
//! vendors ARC installs into with the files each installer owns, a fixture
//! HOME, workspace and system root, built `arcctl` with a cleared
//! environment, the held vendor lock and an observed-state wait.
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::Instant,
};

/// The documented global or managed paths of the vendor fact table
/// (closing.md), rerooted under the fixture system root.
pub const GLOBAL_PATHS: [&str; 4] = [
    "Library/Application Support/ClaudeCode/managed-settings.json",
    "etc/codex/hooks.json",
    "etc/codex/config.toml",
    "Library/Application Support/Cursor/hooks.json",
];

/// One vendor ARC installs into, with the files its installer owns.
#[derive(Clone, Copy, Debug)]
pub struct Vendor {
    pub name: &'static str,
    pub dir: &'static str,
    pub settings: &'static str,
    pub lock: &'static str,
    pub identity: Option<&'static str>,
}

pub const VENDORS: [Vendor; 3] = [
    Vendor {
        name: "claude",
        dir: ".claude",
        settings: "settings.json",
        lock: "settings.json.arc-claude-lock",
        identity: Some("settings.json.arc-claude-id"),
    },
    Vendor {
        name: "codex",
        dir: ".codex",
        settings: "hooks.json",
        lock: "hooks.json.arc-codex-lock",
        identity: Some("hooks.json.arc-codex-id"),
    },
    Vendor {
        name: "cursor",
        dir: ".cursor",
        settings: "hooks.json",
        lock: ".hooks.json.arc.lock",
        identity: None,
    },
];

impl Vendor {
    pub fn settings_in(&self, root: &Path) -> PathBuf {
        root.join(self.dir).join(self.settings)
    }
    pub fn lock_in(&self, root: &Path) -> PathBuf {
        root.join(self.dir).join(self.lock)
    }
    pub fn identity_in(&self, root: &Path) -> Option<PathBuf> {
        self.identity.map(|name| root.join(self.dir).join(name))
    }
    /// Settings, identity and lock bytes; None where a file is absent.
    pub fn state(&self, root: &Path) -> [Option<Vec<u8>>; 3] {
        [
            fs::read(self.settings_in(root)).ok(),
            self.identity_in(root).and_then(|path| fs::read(path).ok()),
            fs::read(self.lock_in(root)).ok(),
        ]
    }
    /// ARC temporaries left in the vendor directory.
    pub fn temporaries(&self, root: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(root.join(self.dir)) else {
            return Vec::new();
        };
        entries
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".arc-") && name.ends_with(".tmp"))
            .collect()
    }
    /// Every other vendor's directory, byte for byte.
    pub fn others(&self, root: &Path) -> BTreeSet<(PathBuf, Vec<u8>)> {
        VENDORS
            .iter()
            .filter(|other| other.name != self.name)
            .flat_map(|other| {
                let dir = root.join(other.dir);
                if dir.exists() {
                    snapshot(&dir)
                } else {
                    BTreeSet::new()
                }
            })
            .collect()
    }
}

pub struct Fixture {
    pub root: PathBuf,
    pub home: PathBuf,
    pub system: PathBuf,
    pub workspace: PathBuf,
    pub logs: PathBuf,
}

impl Fixture {
    pub fn new(label: &str) -> Self {
        let root = PathBuf::from("/tmp").join(format!(
            "arc-{label}-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let home = root.join("home");
        let system = root.join("system");
        let workspace = root.join("workspace");
        let logs = root.join("logs");
        for dir in [&home, &system, &workspace, &logs] {
            fs::create_dir_all(dir).unwrap();
        }
        for path in GLOBAL_PATHS {
            let path = system.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"documented global sentinel").unwrap();
        }
        Self {
            root,
            home,
            system,
            workspace,
            logs,
        }
    }

    /// Built `arcctl` with only fixture configuration.
    pub fn arcctl(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .args(args)
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env(arc_core::ARC_SOCKET_PATH, self.root.join("missing.sock"))
            .env(arc_core::ARC_DB_PATH, self.root.join("arc.db"))
            .env("ARC_PLUGINS_SYSTEM_ROOT", &self.system)
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        crate::instrumentation::forward(&mut command);
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        crate::child_watchdog::output(&mut self.arcctl(args), "arcctl hooks").unwrap()
    }

    /// Start built `arcctl` with stderr in a log file (no shared pipe), so
    /// the test can observe its progress while it waits at a held lock.
    pub fn start(&self, args: &[&str], log: &str) -> (crate::child_watchdog::Owned, PathBuf) {
        let log = self.logs.join(log);
        let mut command = self.arcctl(args);
        command
            .stdout(Stdio::null())
            .stderr(Stdio::from(File::create(&log).unwrap()));
        (
            crate::child_watchdog::Owned::spawn(&mut command).unwrap(),
            log,
        )
    }

    /// A previously installed entry from another arcctl path: a different
    /// executable in the workspace's parent fixture.
    pub fn old_executable(&self) -> PathBuf {
        let path = self.root.join("old arcctl's bin").join("arcctl");
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }
}

/// Every path and file content under `root`.
pub fn snapshot(root: &Path) -> BTreeSet<(PathBuf, Vec<u8>)> {
    let mut entries = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            let bytes = if meta.is_file() {
                fs::read(&path).unwrap()
            } else {
                Vec::new()
            };
            if meta.is_dir() {
                pending.push(path.clone());
            }
            entries.insert((path, bytes));
        }
    }
    entries
}

/// The vendor's installer lock, held by the test until dropped.
pub struct Held(File);

impl Held {
    pub fn new(path: &Path) -> Self {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .unwrap();
        // SAFETY: the descriptor is open for the call.
        assert_eq!(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) }, 0);
        Self(file)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the descriptor is still open.
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

/// No process keeps the advisory lock on `path`. A child forked by another
/// test thread can briefly share a just-closed descriptor until its exec,
/// so wait on the observed lock state within the diagnostic watchdog.
pub fn unlocked(path: &Path) -> bool {
    let file = File::open(path).unwrap();
    let deadline = Instant::now() + crate::child_watchdog::WATCHDOG;
    loop {
        // SAFETY: the descriptor is open for the call.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) };
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::yield_now();
    }
}

/// Wait, with a 60 s diagnostic watchdog, until the running child's stderr
/// log contains `needle`; the child must still be running.
pub fn await_text(child: &mut crate::child_watchdog::Owned, log: &Path, needle: &str) -> String {
    let deadline = Instant::now() + crate::child_watchdog::WATCHDOG;
    loop {
        let text = fs::read_to_string(log).unwrap_or_default();
        if text.contains(needle) {
            return text;
        }
        if let Some(status) = child.child.try_wait().unwrap() {
            panic!("arcctl exited {status} before {needle:?}: {text}");
        }
        assert!(
            Instant::now() < deadline,
            "arcctl did not print {needle:?} within the watchdog: {text}"
        );
        thread::yield_now();
    }
}
