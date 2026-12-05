//! Fixture repositories, ages and activity holders for the Lane A target.
#![allow(dead_code)] // Each test module uses the subset it needs.
use crate::{child_watchdog, instrumentation, native, sweep_daemon::SweepDaemon};
use serde_json::Value;
use std::{
    ffi::CString,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const DAY: u64 = 24 * 60 * 60;
const WATCHDOG: Duration = Duration::from_secs(60);

/// A running daemon with a registered-folder candidate `home/work`.
pub struct Lab {
    pub daemon: SweepDaemon,
    /// Canonical `home/work` (created, not yet registered).
    pub work: PathBuf,
    /// Canonical `home/other` (never registered).
    pub other: PathBuf,
}

impl Lab {
    pub fn start() -> Self {
        Self::from(SweepDaemon::prepare())
    }

    /// Start a prepared daemon (stubs already written into its PATH).
    pub fn from(prepared: SweepDaemon) -> Self {
        for name in ["work", "other"] {
            fs::create_dir_all(prepared.home.join(name)).unwrap();
        }
        let work = fs::canonicalize(prepared.home.join("work")).unwrap();
        let other = fs::canonicalize(prepared.home.join("other")).unwrap();
        Self {
            daemon: prepared.start(),
            work,
            other,
        }
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.work.join(relative)
    }

    pub fn ok(&self, args: &[&str]) -> String {
        let output = self.daemon.arcctl(args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        SweepDaemon::stdout(&output)
    }

    pub fn register(&self, path: &Path) -> Value {
        self.daemon
            .json(&["sweep", "roots", "add", path.to_str().unwrap()])
    }

    /// `arcctl sweep run --now --kind project --json`: the pass result.
    pub fn run(&self) -> Value {
        self.daemon
            .json(&["sweep", "run", "--now", "--kind", "project"])["result"]
            .clone()
    }

    pub fn history(&self) -> Vec<Value> {
        let value = self
            .daemon
            .json(&["sweep", "history", "--kind", "project", "--limit", "200"]);
        value["entries"].as_array().unwrap().clone()
    }

    /// The Activity row whose masked path ends with `suffix`.
    pub fn entry(&self, suffix: &str) -> Option<Value> {
        self.history()
            .into_iter()
            .find(|entry| entry["masked_path"].as_str().unwrap().ends_with(suffix))
    }

    pub fn set_switch(&self, key: &str, on: bool) {
        self.ok(&["switch", "set", key, if on { "on" } else { "off" }]);
    }

    /// A read-only query of the daemon's database, one row per line.
    pub fn sql(&self, query: &str) -> String {
        self.sqlite(query, true)
    }

    /// Seed the crash boundary while the daemon is stopped. The identities
    /// and candidate rows originate from the real daemon's scan.
    pub fn seed_interrupted_deletions(&mut self) {
        self.daemon.stop();
        assert_eq!(
            self.sqlite(
                "UPDATE gc_operations SET state='DELETING',started_at=updated_at
                WHERE ledger_kind='project' AND state='ELIGIBLE'; SELECT changes()",
                false
            ),
            "2\n"
        );
    }

    fn sqlite(&self, query: &str, readonly: bool) -> String {
        let mut command = Command::new("/usr/bin/sqlite3");
        command
            .env_clear()
            .env("HOME", &self.daemon.home)
            .env("PATH", "/usr/bin:/bin");
        if readonly {
            command.arg("-readonly");
        }
        command
            .arg(&self.daemon.fixture.database)
            .arg(query)
            .stdin(Stdio::null());
        instrumentation::forward(&mut command);
        let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Wait (on observed state, with a 60 s watchdog) for a condition.
    pub fn wait_for(&self, label: &str, mut done: impl FnMut() -> bool) {
        wait(label, &mut done);
    }

    /// Stop and start the daemon on the same database (a restart).
    pub fn restart(&mut self) {
        self.daemon.stop();
        // The runtime report is opened with create_new; a crash (SIGKILL)
        // leaves it behind, so the restart clears the stale report first.
        let _ = fs::remove_file(self.daemon.fixture.root.join("runtime.json"));
        let mut command = self.daemon.fixture.command();
        command.env_clear();
        self.daemon.fixture.configure(&mut command);
        command
            .env("HOME", &self.daemon.home)
            .env("XDG_CONFIG_HOME", self.daemon.home.join(".config"))
            .env("PATH", &self.daemon.path)
            .env(
                "ARC_PLUGINS_SYSTEM_ROOT",
                self.daemon.fixture.root.join("system"),
            );
        instrumentation::forward(&mut command);
        let mut process = native::OwnedChild::new(command.spawn().unwrap());
        self.daemon
            .fixture
            .wait_for(&mut process, "arc-daemon ready.");
        self.daemon.process = Some(process);
    }
}

pub fn wait(label: &str, done: &mut dyn FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WATCHDOG, "watchdog: {label}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `git` with a cleared environment and fixed identity.
pub fn git(home: &Path, dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("/usr/bin/git");
    command
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=ARC Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "protocol.file.allow=always",
        ])
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null());
    instrumentation::forward(&mut command);
    let output = child_watchdog::output(&mut command, &format!("git {args:?}")).unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

pub fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'a'; bytes]).unwrap();
}

/// A named pipe: opening it for reading blocks until a writer appears, so
/// any content read of it would stall the daemon's pass.
pub fn fifo(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let name = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: a valid NUL-terminated path; mkfifo only creates the node.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0, "{path:?}");
}

/// A committed repository with `.gitignore` and the given tracked files.
pub fn repo(home: &Path, path: &Path, gitignore: &str, tracked: &[&str]) -> PathBuf {
    fs::create_dir_all(path).unwrap();
    git(home, path, &["init", "-q"]);
    fs::write(path.join(".gitignore"), gitignore).unwrap();
    for file in tracked {
        write(&path.join(file), 64);
    }
    git(home, path, &["add", "-A"]);
    git(home, path, &["commit", "-q", "-m", "fixture"]);
    path.to_path_buf()
}

fn seconds_ago(days: u64) -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    (now - days * DAY) as i64
}

fn set_times(path: &Path, atime: i64, mtime: i64) {
    let name = CString::new(path.as_os_str().as_bytes()).unwrap();
    let times = [
        libc::timespec {
            tv_sec: atime,
            tv_nsec: 0,
        },
        libc::timespec {
            tv_sec: mtime,
            tv_nsec: 0,
        },
    ];
    // SAFETY: name is NUL terminated and times is two valid timespecs.
    let result = unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            name.as_ptr(),
            times.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    assert_eq!(result, 0, "utimensat {}", path.display());
}

/// Set the mtime (and atime) of a whole tree `days` in the past; children
/// first, so a directory keeps its own past time.
pub fn age(path: &Path, days: u64) {
    age_split(path, days, days);
}

/// Like [`age`] with a separate atime (atime must never protect).
pub fn age_split(path: &Path, mtime_days: u64, atime_days: u64) {
    let metadata = fs::symlink_metadata(path).unwrap();
    if metadata.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            age_split(&entry.unwrap().path(), mtime_days, atime_days);
        }
    }
    set_times(path, seconds_ago(atime_days), seconds_ago(mtime_days));
}

/// Make the repository's last Git activity (HEAD reflog, index) `days` old.
pub fn age_git(repo: &Path, days: u64) {
    for name in ["logs/HEAD", "index"] {
        age_git_file(repo, name, days);
    }
}

pub fn age_git_file(repo: &Path, name: &str, days: u64) {
    let git_dir = repo.join(".git");
    let git_dir = if git_dir.is_dir() {
        git_dir
    } else {
        // A worktree or submodule: `.git` names the real directory.
        let text = fs::read_to_string(&git_dir).unwrap();
        let target = text.trim().strip_prefix("gitdir: ").unwrap();
        repo.join(target)
    };
    let path = git_dir.join(name);
    if path.exists() {
        set_times(&path, seconds_ago(days), seconds_ago(days));
    }
}

/// A fixture process holding a cwd or an open file; killed on drop.
pub struct Holder(native::OwnedChild);

impl Holder {
    /// A process whose cwd is `dir`.
    pub fn cwd(dir: &Path, home: &Path) -> Self {
        let mut command = Command::new("/bin/sleep");
        command
            .env_clear()
            .env("HOME", home)
            .env("PATH", "/usr/bin:/bin")
            .arg("600")
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        instrumentation::forward(&mut command);
        Self(native::OwnedChild::new(command.spawn().unwrap()))
    }

    /// A process holding `file` open (cwd `/`); returns once it is open.
    pub fn open(file: &Path, marker: &Path) -> Self {
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("HOME", marker.parent().unwrap())
            .env("PATH", "/usr/bin:/bin")
            .args([
                "-c",
                "exec 3<\"$1\" && : > \"$2\" && exec /bin/sleep 600",
                "sh",
            ])
            .arg(file)
            .arg(marker)
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        instrumentation::forward(&mut command);
        let holder = Self(native::OwnedChild::new(command.spawn().unwrap()));
        wait("open-file holder ready", &mut || marker.exists());
        holder
    }
}

/// Whether `path` still exists (without following a final symlink).
pub fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}
