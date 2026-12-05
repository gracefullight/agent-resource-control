//! The shared production-path harness of the vendor-adapter lanes
//! (contract `.arc-verify/phase-2-vendor-adapters/contract.md`). Contract
//! owned: lanes read it and never edit it. A lane binary declares, at its
//! root, exactly these modules and then includes this one:
//!
//! ```ignore
//! #[path = "../../arc-daemon/tests/support/child_watchdog.rs"] mod child_watchdog;
//! #[path = "../../arc-daemon/tests/support/mod.rs"] mod coordination;
//! #[path = "../../arc-daemon/tests/support/instrumentation.rs"] mod instrumentation;
//! #[allow(dead_code)] #[path = "../../arc-daemon/tests/support/native_fixture.rs"] mod native;
//! #[path = "fixtures/plugins_daemon.rs"] mod plugins_daemon;
//! #[allow(dead_code)] #[path = "vendor_lane_support/mod.rs"] mod vendor_lane_support;
//! ```
//!
//! Every process gets a cleared environment, the fixture's temporary HOME,
//! an explicit PATH, explicit socket and database paths and
//! LLVM_PROFILE_FILE (`instrumentation::forward`). The daemon and every
//! background child are killed on drop on every exit path, and the fixture
//! directory is removed with the daemon fixture. Waits observe state under
//! a 60 s diagnostic watchdog. Children read standard input from a file and
//! write streams to files, so no piped child shares an EOF pipe with a
//! concurrently spawned process.
pub mod community;
pub mod existing_hook;

use crate::{child_watchdog, instrumentation, plugins_daemon::Daemon};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Output, Stdio},
    time::{Duration, Instant},
};

/// The built `arcctl`, shell-quoted as the installers record it.
pub fn quoted_arcctl() -> String {
    format!("'{}'", env!("CARGO_BIN_EXE_arcctl").replace('\'', "'\\''"))
}

/// One lane fixture: a real resident daemon in a temporary HOME, the
/// offline `cargo` stub first on PATH, and a project (a git work tree).
pub struct Lane {
    pub daemon: Daemon,
    pub stub: Stub,
    pub project: PathBuf,
    sequence: std::cell::Cell<u32>,
}

impl Lane {
    /// Callers hold `coordination::serial()` for the whole test.
    pub fn start() -> Self {
        let daemon = Daemon::start();
        let stub = Stub::install(&daemon);
        let project = daemon.fixture.root.join("project");
        for dir in ["objects/info", "objects/pack", "refs/heads", "refs/tags"] {
            fs::create_dir_all(project.join(".git").join(dir)).unwrap();
        }
        fs::write(project.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(project.join(".git/config"), "").unwrap();
        Self {
            daemon,
            stub,
            project,
            sequence: std::cell::Cell::new(0),
        }
    }

    pub fn home(&self) -> &Path {
        &self.daemon.home
    }

    /// Built `arcctl args` in the project, under the watchdog.
    pub fn arcctl(&self, args: &[&str]) -> Output {
        let mut command = self.daemon.arcctl(&self.project);
        command.args(args);
        self.daemon.output(&mut command, "arcctl")
    }

    /// Built `arcctl args`; it must succeed.
    pub fn arcctl_ok(&self, args: &[&str]) -> Output {
        let output = self.arcctl(args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        output
    }

    /// `/bin/sh -c <source>` as a vendor's shell tool or hook runner starts
    /// it: cleared environment, the fixture HOME, PATH and socket, in `cwd`.
    pub fn shell(&self, cwd: &Path, source: &str) -> Command {
        let mut shell = Command::new("/bin/sh");
        shell
            .args(["-c", source])
            .env_clear()
            .env("HOME", &self.daemon.home)
            .env("PATH", &self.daemon.path)
            .env(arc_core::ARC_SOCKET_PATH, &self.daemon.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &self.daemon.fixture.database)
            .current_dir(cwd)
            .stdin(Stdio::null());
        instrumentation::forward(&mut shell);
        shell
    }

    /// A fresh path under the fixture root.
    pub fn scratch(&self, name: &str) -> PathBuf {
        let n = self.sequence.get() + 1;
        self.sequence.set(n);
        self.daemon.fixture.root.join(format!("{n}-{name}"))
    }

    /// Run an installed hook `command` as the vendor runs it, with
    /// `event` on standard input (read from a file), in `cwd`.
    pub fn run_hook(&self, command: &str, event: &[u8], cwd: &Path) -> Output {
        let input = self.scratch("event.json");
        fs::write(&input, event).unwrap();
        let script = format!("exec <'{}'\n{command}", input.display());
        let mut shell = self.shell(cwd, &script);
        self.daemon.output(&mut shell, "installed hook")
    }

    /// Start `source` in the vendor shell with its streams in files.
    pub fn spawn(&self, cwd: &Path, source: &str, extra: &[(&str, &Path)]) -> Running {
        let out = self.scratch("out");
        let err = self.scratch("err");
        let mut shell = self.shell(cwd, source);
        for (name, value) in extra {
            shell.env(name, value);
        }
        shell
            .stdout(fs::File::create(&out).unwrap())
            .stderr(fs::File::create(&err).unwrap());
        Running {
            child: child_watchdog::Owned::spawn(&mut shell).unwrap(),
            out,
            err,
        }
    }

    /// An independent managed build that holds the only Build permit until
    /// released (or dropped).
    pub fn hold_build_permit(&self) -> PermitHolder {
        let ready = self.scratch("hold-ready");
        let release = self.scratch("hold-release");
        let source = format!("{} exec -- cargo build", quoted_arcctl());
        let running = self.spawn(
            &self.project,
            &source,
            &[("HOLD_READY", &ready), ("HOLD_UNTIL", &release)],
        );
        eventually("the holder has its Build permit", || ready.exists());
        PermitHolder {
            running: Some(running),
            release,
        }
    }

    /// The number of Traffic entries waiting in the queue.
    pub fn queued(&self) -> usize {
        self.sqlite("SELECT count(*) FROM traffic_entries WHERE state='QUEUED'")
            .parse()
            .unwrap()
    }

    /// The number of job records.
    pub fn jobs(&self) -> usize {
        self.sqlite("SELECT count(*) FROM jobs").parse().unwrap()
    }

    /// One read-only SQLite query of the fixture database.
    pub fn sqlite(&self, sql: &str) -> String {
        let mut command = Command::new("/usr/bin/sqlite3");
        command.env_clear().env("HOME", &self.daemon.home).args([
            "-readonly",
            self.daemon.fixture.database.to_str().unwrap(),
            sql,
        ]);
        let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    /// The direct run of `source` in the vendor shell, without ARC.
    pub fn direct(&self, source: &str) -> Ran {
        let output = self
            .daemon
            .output(&mut self.shell(&self.project, source), "direct run");
        self.stub
            .last(output.stdout, output.stderr, output.status.code())
    }
}

/// A started background command; killed on drop.
pub struct Running {
    pub child: child_watchdog::Owned,
    pub out: PathBuf,
    pub err: PathBuf,
}

impl Running {
    pub fn wait(&mut self, label: &str) -> ExitStatus {
        self.child.wait(label).unwrap()
    }
    pub fn stdout(&self) -> Vec<u8> {
        fs::read(&self.out).unwrap()
    }
    pub fn stderr(&self) -> Vec<u8> {
        fs::read(&self.err).unwrap()
    }
}

/// The Build-permit holder; released and reaped on drop.
pub struct PermitHolder {
    running: Option<Running>,
    release: PathBuf,
}

impl PermitHolder {
    pub fn release(mut self) {
        fs::write(&self.release, "").unwrap();
        let mut running = self.running.take().unwrap();
        assert!(running.wait("permit holder").success());
    }
}

impl Drop for PermitHolder {
    fn drop(&mut self) {
        let _ = fs::write(&self.release, "");
    }
}

/// The offline `cargo`: each start appends its argv to `starts` and
/// records cwd and environment, writes one line to each stream and exits
/// 7. With `HOLD_UNTIL` set it is the permit holder instead: it records
/// only `HOLD_READY` and waits for the `HOLD_UNTIL` file.
pub struct Stub {
    dir: PathBuf,
}

/// What one start of the managed command did.
#[derive(Debug, PartialEq, Eq)]
pub struct Ran {
    pub argv: String,
    pub cwd: String,
    pub env: BTreeMap<String, String>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: Option<i32>,
}

impl Stub {
    pub fn install(daemon: &Daemon) -> Self {
        let dir = daemon.fixture.root.join("stub");
        fs::create_dir_all(&dir).unwrap();
        let q = |name: &str| format!("'{}'", dir.join(name).display());
        let script = format!(
            "#!/bin/sh\nif [ -n \"$HOLD_UNTIL\" ]; then : > \"$HOLD_READY\"; while [ ! -e \"$HOLD_UNTIL\" ]; do /bin/sleep 0.05; done; exit 0; fi\nprintf '%s\\n' \"$*\" >> {}\npwd > {}\n/usr/bin/env > {}\nprintf 'stub-out\\n'\nprintf 'stub-err\\n' >&2\nexit 7\n",
            q("starts"),
            q("cwd"),
            q("env")
        );
        let path = daemon.fixture.root.join("bin/cargo");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir }
    }

    /// Starts of the managed (non-holder) command so far.
    pub fn count(&self) -> usize {
        fs::read_to_string(self.dir.join("starts")).map_or(0, |text| text.lines().count())
    }

    /// The last start's record with the command's own streams and status;
    /// the environment is compared through the shared instrumentation helper.
    pub fn last(&self, stdout: Vec<u8>, stderr: Vec<u8>, status: Option<i32>) -> Ran {
        let read = |name: &str| fs::read_to_string(self.dir.join(name)).unwrap();
        let mut env: BTreeMap<String, String> = read("env")
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let mut expected = BTreeMap::new();
        instrumentation::include_expected(&mut expected);
        instrumentation::normalize_actual(&mut env, &expected);
        Ran {
            argv: read("starts").lines().last().unwrap().to_owned(),
            cwd: read("cwd").trim_end().to_owned(),
            env,
            stdout,
            stderr,
            status,
        }
    }
}

/// The managed run compared with the direct run: only `arcctl exec`'s
/// documented additions differ — the lineage claim in the child
/// environment and, when it waited, the queue notice before the child's
/// stderr. Returns whether a queue notice was printed.
pub fn assert_unchanged(mut managed: Ran, expected: &Ran) -> bool {
    let lineage = managed.env.remove("ARC_TRAFFIC_LINEAGE");
    assert!(
        lineage.is_none_or(|l| l.len() == 64 && l.bytes().all(|b| b.is_ascii_hexdigit())),
        "{managed:?}"
    );
    let stderr = String::from_utf8(managed.stderr.clone()).unwrap();
    let (notice, child) = stderr
        .split_once("stub-err\n")
        .unwrap_or_else(|| panic!("child stderr missing: {stderr}"));
    assert!(child.is_empty(), "{stderr}");
    let queued = !notice.is_empty();
    if queued {
        assert!(
            notice.starts_with("QUEUED\n") && notice.contains("\nReference: "),
            "{stderr}"
        );
    }
    managed.stderr = b"stub-err\n".to_vec();
    assert_eq!(&managed, expected);
    queued
}

/// The bytes (or absence) of each file, for a both-scope round trip.
pub fn snapshot(files: &[PathBuf]) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    files
        .iter()
        .map(|path| (path.clone(), fs::read(path).ok()))
        .collect()
}

/// The absolute `bun`, resolved from the test runner's PATH, for a lane
/// fixture that loads a generated extension. Fails with an actionable
/// message when bun is absent; the fixture passes its directory
/// explicitly on the cleared-environment PATH.
pub fn bun() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join("bun"))
        .find(|candidate| {
            fs::metadata(candidate)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .unwrap_or_else(|| {
            panic!(
                "bun is required by this lane's extension test and was not found on PATH; \
                 install it (https://bun.sh) or add its directory to PATH, then rerun"
            )
        })
}

/// `value`'s JSON bytes.
pub fn json(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}

/// Poll an observed condition under a 60 s diagnostic watchdog.
pub fn eventually(label: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "watchdog (60 s): {label}");
        std::thread::sleep(Duration::from_millis(20));
    }
}
