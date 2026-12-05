//! The Lane A rig: a real daemon with an explicit `ARC_GIT_PATH`, a fixture
//! repository under the temporary HOME, agent Worktrees born through built
//! `arcctl exec -- git worktree add` and user Worktrees made by plain `git`.
#![allow(dead_code)] // Each test uses the subset it needs.
use crate::{
    child_watchdog, instrumentation,
    lab::{self, Lab},
    sweep_daemon::SweepDaemon,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

pub const GIT: &str = "/usr/bin/git";
const IDENTITY: [&str; 4] = [
    "-c",
    "user.name=ARC Fixture",
    "-c",
    "user.email=fixture@example.invalid",
];

pub struct Rig {
    pub lab: Lab,
    /// The fixture repository (its main worktree), canonical.
    pub repo: PathBuf,
    /// `ARC_SWEEP_START_BARRIER`, when the rig was started with one.
    pub barrier: Option<PathBuf>,
}

impl Rig {
    pub fn start() -> Self {
        Self::configured(false)
    }

    /// With the start barrier directory configured on the daemon.
    pub fn with_barrier() -> Self {
        Self::configured(true)
    }

    fn configured(barrier: bool) -> Self {
        let mut prepared = SweepDaemon::prepare().with_env("ARC_GIT_PATH", GIT);
        let directory = prepared.fixture.root.join("barrier");
        if barrier {
            fs::create_dir_all(&directory).unwrap();
            prepared = prepared.with_env("ARC_SWEEP_START_BARRIER", &directory);
        }
        Self::over(Lab::from(prepared), barrier.then_some(directory))
    }

    /// The fixture repository on a started lab whose daemon has
    /// `ARC_GIT_PATH` (and, with `barrier`, `ARC_SWEEP_START_BARRIER` naming
    /// that directory) configured.
    pub fn over(lab: Lab, barrier: Option<PathBuf>) -> Self {
        let repo = lab.daemon.home.join("project");
        lab::repo(
            &lab.daemon.home,
            &repo,
            "target/\n",
            &["src/lib.rs", "README.md"],
        );
        let repo = fs::canonicalize(repo).unwrap();
        Self { lab, repo, barrier }
    }

    pub fn home(&self) -> &Path {
        &self.lab.daemon.home
    }

    fn target(&self, name: &str) -> PathBuf {
        let parent = self.home().join("wts");
        fs::create_dir_all(&parent).unwrap();
        fs::canonicalize(parent).unwrap().join(name)
    }

    /// Built `arcctl` with the daemon's isolated environment and `git`'s
    /// system configuration ignored.
    pub fn arcctl_command(&self, args: &[&str]) -> Command {
        let daemon = &self.lab.daemon;
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &daemon.home)
            .env("PATH", &daemon.path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &daemon.fixture.database)
            .current_dir(&daemon.home)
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

    /// An agent Worktree: `git worktree add` run by a tracked job through
    /// built `arcctl exec` (its managed birth is PROVEN).
    pub fn agent_worktree(&self, name: &str) -> PathBuf {
        let path = self.target(name);
        let mut args = vec!["exec", "--", GIT];
        args.extend(IDENTITY);
        let repo = self.repo.to_str().unwrap();
        let target = path.to_str().unwrap();
        args.extend(["-C", repo, "worktree", "add", "-b", name, target]);
        let output = self.arcctl(&args);
        assert!(output.status.success(), "{output:?}");
        assert!(path.join(".git").is_file(), "{path:?}");
        path
    }

    /// A Worktree the user made with plain `git` (no managed birth).
    pub fn user_worktree(&self, name: &str) -> PathBuf {
        let path = self.target(name);
        lab::git(
            self.home(),
            &self.repo,
            &["worktree", "add", "-b", name, path.to_str().unwrap()],
        );
        path
    }

    /// One modified tracked file and two untracked files.
    pub fn dirty(&self, worktree: &Path) {
        fs::write(worktree.join("README.md"), b"changed by the agent\n").unwrap();
        lab::write(&worktree.join("notes/a.txt"), 4096);
        lab::write(&worktree.join("b.bin"), 64 * 1024);
    }

    /// The whole tree and its Git activity `days` old.
    pub fn age(&self, worktree: &Path, days: u64) {
        lab::age(worktree, days);
        for name in ["HEAD", "index", "logs/HEAD"] {
            lab::age_git_file(worktree, name, days);
        }
    }

    /// `arcctl sweep run --now --kind worktree --json`: the pass result.
    pub fn run(&self) -> Value {
        self.json(&["sweep", "run", "--now", "--kind", "worktree"])["result"].clone()
    }

    /// `arcctl sweep scan --kind worktree --json`: its one result line.
    pub fn scan(&self) -> Value {
        let output = self.arcctl(&["sweep", "scan", "--kind", "worktree", "--json"]);
        assert!(output.status.success(), "{output:?}");
        let text = SweepDaemon::stdout(&output);
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 1, "{text}");
        lines[0]["result"].clone()
    }

    pub fn json(&self, args: &[&str]) -> Value {
        let mut all = args.to_vec();
        all.push("--json");
        let output = self.arcctl(&all);
        assert!(output.status.success(), "{all:?}: {output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    pub fn text(&self, args: &[&str]) -> String {
        let output = self.arcctl(args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        SweepDaemon::stdout(&output)
    }

    /// The Activity row of `path` (by its masked suffix).
    pub fn entry(&self, path: &Path) -> Value {
        let suffix = format!("/{}", path.file_name().unwrap().to_str().unwrap());
        let history = self.json(&["sweep", "history", "--kind", "worktree", "--limit", "200"]);
        history["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["masked_path"].as_str().unwrap().ends_with(&suffix))
            .cloned()
            .unwrap_or_else(|| panic!("no history row for {path:?}: {history}"))
    }

    pub fn reason(&self, path: &Path) -> Option<String> {
        self.entry(path)["protection_reason"]
            .as_str()
            .map(str::to_owned)
    }

    /// One `sweep.metrics` figure (zero-omitted on the wire).
    pub fn metric(&self, name: &str) -> u64 {
        self.json(&["sweep", "metrics"])[name].as_u64().unwrap_or(0)
    }

    /// Whether `git worktree list` of the repository still names `path`.
    pub fn listed(&self, path: &Path) -> bool {
        let text = lab::git(
            self.home(),
            &self.repo,
            &["worktree", "list", "--porcelain"],
        );
        text.lines()
            .any(|line| line.strip_prefix("worktree ").map(Path::new) == Some(path))
    }

    pub fn set_switch(&self, key: &str, on: bool) {
        self.lab.set_switch(key, on);
    }

    /// A read-only query of the daemon's database.
    pub fn sql(&self, query: &str) -> String {
        self.lab.sql(query)
    }

    /// A write to the daemon's database while it runs (fixture state that
    /// another component would own, such as another session's lease).
    pub fn sql_write(&self, query: &str) {
        let mut command = Command::new("/usr/bin/sqlite3");
        command
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", "/usr/bin:/bin")
            .args(["-cmd", ".timeout 10000"])
            .arg(&self.lab.daemon.fixture.database)
            .arg(query)
            .stdin(Stdio::null());
        instrumentation::forward(&mut command);
        let output = child_watchdog::output(&mut command, "sqlite3 write").unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

/// Every file under `root` with its bytes (symlinks by target), for a
/// byte-for-byte comparison.
pub fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let metadata = fs::symlink_metadata(&path).unwrap();
        if metadata.is_dir() {
            for entry in fs::read_dir(&path).unwrap() {
                stack.push(entry.unwrap().path());
            }
        } else if metadata.file_type().is_symlink() {
            let target = fs::read_link(&path).unwrap();
            files.insert(path, target.into_os_string().into_encoded_bytes());
        } else {
            files.insert(path.clone(), fs::read(&path).unwrap());
        }
    }
    files
}

/// Allocated bytes (`st_blocks` x 512, each inode once) under `roots`.
pub fn allocated(roots: &[&Path]) -> u64 {
    let mut seen = HashSet::new();
    let mut total = 0;
    let mut stack: Vec<PathBuf> = roots.iter().map(|p| p.to_path_buf()).collect();
    while let Some(path) = stack.pop() {
        let metadata = fs::symlink_metadata(&path).unwrap();
        if seen.insert((metadata.dev(), metadata.ino())) {
            total += metadata.blocks() * 512;
        }
        if metadata.is_dir() {
            for entry in fs::read_dir(&path).unwrap() {
                stack.push(entry.unwrap().path());
            }
        }
    }
    total
}

/// The worktree's administrative directory in the main repository.
pub fn admin(worktree: &Path) -> PathBuf {
    let text = fs::read_to_string(worktree.join(".git")).unwrap();
    PathBuf::from(text.trim().strip_prefix("gitdir: ").unwrap())
}

/// `policy.changed` audit rows of `key`, read-only through sqlite3.
pub fn changes(database: &Path, key: &str) -> Vec<Value> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-readonly", "-json", "-cmd", ".timeout 10000"])
        .arg(database)
        .arg(format!(
            "SELECT json_extract(payload_redacted_json,'$.before.enabled') AS before,
                json_extract(payload_redacted_json,'$.after.enabled') AS after
             FROM audit_events WHERE event_type='policy.changed' AND entity_id='{key}'
             ORDER BY rowid"
        ));
    let output = child_watchdog::output(&mut command, "sqlite3 read").unwrap();
    assert!(output.status.success(), "{output:?}");
    if output.stdout.is_empty() {
        Vec::new()
    } else {
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

/// Start `sweep run --now --kind worktree` and wait until it reaches the
/// `worktree-delete` start barrier (after the claim, before revalidation).
pub fn run_to_barrier(rig: &Rig) -> std::thread::JoinHandle<std::process::Output> {
    let barrier = rig.barrier.clone().unwrap();
    let mut command =
        rig.arcctl_command(&["sweep", "run", "--now", "--kind", "worktree", "--json"]);
    let run =
        std::thread::spawn(move || child_watchdog::output(&mut command, "sweep run").unwrap());
    lab::wait("worktree-delete barrier reached", &mut || {
        barrier.join("worktree-delete.reached").exists()
    });
    run
}
