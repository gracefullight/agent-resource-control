//! A real resident daemon and the built `arcctl` for the Phase 4 targets
//! (contract, wave 1; shared read-only by Lanes A, B and C).
//!
//! [`Mode::Production`] starts the verified `arc-daemon`. [`Mode::Pressure`]
//! starts `arc-pressure-daemon-fixture`, whose only injected inputs are the
//! native memory pressure (`ARC_PRESSURE_CONTROL`, file `pressure`) and swap
//! sample (`ARC_SWAP_CONTROL`, file `swap`, decimal bytes) and the disk I/O
//! rate (`ARC_DISK_IO_CONTROL`, file `disk_io`, decimal bytes per second,
//! 0 unless a target sets it); every job,
//! measurement, permit and decision is production code. Every process gets
//! a cleared environment, the fixture's temporary HOME, an explicit PATH
//! (`<fixture>/bin:/usr/bin:/bin`), explicit socket, database and tuning
//! paths and LLVM_PROFILE_FILE through the shared instrumentation helper.
//! The daemon is stopped and the fixture directory removed on drop on every
//! exit path. Waits poll observed state with a 60 s diagnostic watchdog.
//! Callers hold `coordination::serial()`.
#![allow(dead_code)] // Each target uses the subset it needs.
use crate::{child_watchdog, instrumentation, native, sweep_daemon};
use std::{
    cell::RefCell,
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Output, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Production,
    Pressure,
}

pub struct PolicyDaemon {
    pub process: Option<native::OwnedChild>,
    pub fixture: native::Fixture,
    pub mode: Mode,
    pub home: PathBuf,
    /// The first PATH entry; empty unless the test writes a stub into it.
    pub bin: PathBuf,
    pub path: OsString,
    pub env: Vec<(String, OsString)>,
    /// The persistent read-only session behind [`Self::rows`].
    reader: RefCell<Option<Reader>>,
}

impl PolicyDaemon {
    /// Prepare the fixture without starting the daemon.
    pub fn prepare(mode: Mode) -> Self {
        let production = sweep_daemon::daemon_binary();
        let binary = match mode {
            Mode::Production => production,
            Mode::Pressure => {
                let binary = production.with_file_name("arc-pressure-daemon-fixture");
                assert!(
                    binary.is_file(),
                    "missing {}: with the same CARGO_TARGET_DIR, run cargo build -p arc-daemon --bin arc-pressure-daemon-fixture",
                    binary.display()
                );
                binary
            }
        };
        let fixture = native::Fixture::with_binary(binary);
        let home = fixture.root.join("home");
        let bin = fixture.root.join("bin");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let mut path = bin.clone().into_os_string();
        path.push(":/usr/bin:/bin");
        let daemon = Self {
            process: None,
            fixture,
            mode,
            home,
            bin,
            path,
            env: Vec::new(),
            reader: RefCell::new(None),
        };
        if mode == Mode::Pressure {
            daemon.set_pressure("Normal");
            daemon.set_swap(0);
            daemon.set_disk_io(0);
        }
        daemon
    }

    /// Add explicit daemon configuration before [`Self::start`].
    pub fn with_env(mut self, name: &str, value: impl Into<OsString>) -> Self {
        self.env.push((name.to_owned(), value.into()));
        self
    }

    /// Write the explicit tuning file (`ARC_POLICY_TUNING_FILE`, a JSON
    /// subset of `arc_policy::learning::PolicyTuning`).
    pub fn with_tuning(self, json: &serde_json::Value) -> Self {
        let path = self.fixture.root.join("tuning.json");
        fs::write(&path, json.to_string()).unwrap();
        self.with_env("ARC_POLICY_TUNING_FILE", path)
    }

    /// Write an executable stub script into the fixture's PATH directory.
    pub fn stub(&self, name: &str, script: &str) -> PathBuf {
        let path = self.bin.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// The injected memory pressure: `Normal`, `Warning` (the SRS "High"),
    /// `Critical`, `Unsupported` or `Denied`.
    pub fn set_pressure(&self, level: &str) {
        assert_eq!(self.mode, Mode::Pressure);
        fs::write(self.fixture.root.join("pressure"), level).unwrap();
    }

    /// The injected `swap_used_bytes`.
    pub fn set_swap(&self, bytes: u64) {
        assert_eq!(self.mode, Mode::Pressure);
        fs::write(self.fixture.root.join("swap"), bytes.to_string()).unwrap();
    }

    /// The injected host disk I/O rate in bytes per second (TRF-012).
    pub fn set_disk_io(&self, bytes_per_sec: u64) {
        assert_eq!(self.mode, Mode::Pressure);
        // Replaced atomically, so the sampler never reads a torn value.
        let staged = self.fixture.root.join("disk_io.staged");
        fs::write(&staged, bytes_per_sec.to_string()).unwrap();
        fs::rename(staged, self.fixture.root.join("disk_io")).unwrap();
    }

    pub fn start(mut self) -> Self {
        let mut command = self.fixture.command();
        command.env_clear();
        self.fixture.configure(&mut command);
        command
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("PATH", &self.path)
            .env("ARC_PLUGINS_SYSTEM_ROOT", self.fixture.root.join("system"));
        if self.mode == Mode::Pressure {
            command
                .env("ARC_PRESSURE_CONTROL", self.fixture.root.join("pressure"))
                .env("ARC_SWAP_CONTROL", self.fixture.root.join("swap"))
                .env("ARC_DISK_IO_CONTROL", self.fixture.root.join("disk_io"));
        }
        for (name, value) in &self.env {
            command.env(name, value);
        }
        instrumentation::forward(&mut command);
        let mut process = native::OwnedChild::new(command.spawn().unwrap());
        self.fixture.wait_for(&mut process, "arc-daemon ready.");
        self.process = Some(process);
        self
    }

    /// A built `arcctl` command with the same isolated environment.
    pub fn arcctl_command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", &self.path)
            .env(arc_core::ARC_SOCKET_PATH, &self.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &self.fixture.database)
            .current_dir(&self.home)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        command
    }

    pub fn arcctl(&self, args: &[&str]) -> Output {
        let mut command = self.arcctl_command(args);
        child_watchdog::output(&mut command, &format!("arcctl {}", args.join(" "))).unwrap()
    }

    /// `arcctl <args> --json` that must succeed, parsed.
    pub fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut all = args.to_vec();
        all.push("--json");
        let output = self.arcctl(&all);
        assert!(output.status.success(), "{all:?}: {output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    /// Rows of a read-only SQL query against the daemon's database, read on
    /// one persistent `sqlite3 -readonly -json` session (see [`Reader`]).
    pub fn rows(&self, sql: &str) -> Vec<serde_json::Value> {
        let mut reader = self.reader.borrow_mut();
        let database = &self.fixture.database;
        let stderr = self.fixture.root.join("rows-reader.stderr");
        reader
            .get_or_insert_with(|| Reader::open(database, stderr))
            .rows(sql)
    }

    /// Execute SQL (fixture seeding only, never a decision the test asserts).
    pub fn execute(&self, sql: &str) {
        query(&self.fixture.database, &[], sql);
    }

    /// The `policy.changed` rows of one switch key (`{"before","after"}`).
    pub fn policy_changes(&self, key: &str) -> Vec<serde_json::Value> {
        sweep_daemon::policy_changes(&self.fixture.database, key)
    }

    pub fn database(&self) -> &Path {
        &self.fixture.database
    }

    pub fn stop(&mut self) {
        // The daemon stays the last connection to close its database.
        self.reader.get_mut().take();
        if let Some(mut process) = self.process.take() {
            process.stop(libc::SIGTERM);
        }
    }
}

impl Drop for PolicyDaemon {
    fn drop(&mut self) {
        self.stop();
    }
}

fn query(database: &Path, flags: &[&str], sql: &str) -> Vec<serde_json::Value> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(flags)
        .args(["-json", "-cmd", ".timeout 10000"])
        .arg(database)
        .arg(sql);
    let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
    assert!(output.status.success(), "{output:?}");
    if output.stdout.is_empty() {
        Vec::new()
    } else {
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

/// One persistent read-only `/usr/bin/sqlite3` session, so a poll of
/// observed rows is one statement on an open connection instead of one
/// process spawn: the same flags as [`query`] (`-readonly`, `-json`,
/// `.timeout 10000`) plus `-bail`, so a failing statement ends the session
/// and the read panics with its stderr. Each statement is its own autocommit
/// read and sees every row the daemon committed before it. A sentinel row
/// ends each reply; a reply line has a 60 s diagnostic watchdog. The session
/// (cleared environment, pipes to this fixture only, stderr to a fixture
/// file) is killed and reaped on drop, before the daemon stops.
struct Reader {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    stderr: PathBuf,
}

const READER_END: &str = "arc_policy_rows_end";

impl Reader {
    fn open(database: &Path, stderr: PathBuf) -> Self {
        let mut child = Command::new("/usr/bin/sqlite3")
            .env_clear()
            .args(["-readonly", "-bail", "-json", "-cmd", ".timeout 10000"])
            .arg(database)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(&stderr).unwrap())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    return;
                }
            }
        });
        Self {
            child,
            stdin,
            lines,
            stderr,
        }
    }

    fn rows(&mut self, sql: &str) -> Vec<serde_json::Value> {
        let sql = sql.trim().trim_end_matches(';');
        if let Err(error) = writeln!(self.stdin, "{sql};\nSELECT 1 AS {READER_END};")
            .and_then(|()| self.stdin.flush())
        {
            panic!("sqlite3 reader closed ({error}): {}", self.error());
        }
        let end = format!("[{{\"{READER_END}\":1}}]");
        let mut reply = String::new();
        loop {
            match self.lines.recv_timeout(Duration::from_secs(60)) {
                Ok(line) if line == end => break,
                Ok(line) => reply.push_str(&line),
                Err(RecvTimeoutError::Timeout) => {
                    panic!("watchdog: no sqlite3 reply within 60 s to {sql}")
                }
                Err(RecvTimeoutError::Disconnected) => {
                    panic!("sqlite3 reader ended on {sql}: {}", self.error())
                }
            }
        }
        if reply.is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(&reply).unwrap_or_else(|error| panic!("{error}: {reply}"))
        }
    }

    fn error(&self) -> String {
        fs::read_to_string(&self.stderr).unwrap_or_default()
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Poll observed state until `done` holds; a 60 s diagnostic watchdog names
/// `what` and the last observation. Never a fixed sleep budget.
pub fn eventually<T: std::fmt::Debug>(
    what: &str,
    mut observe: impl FnMut() -> T,
    done: impl Fn(&T) -> bool,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let value = observe();
        if done(&value) {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "watchdog: {what} not observed within 60 s; last: {value:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
