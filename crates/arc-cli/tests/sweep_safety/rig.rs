//! The Lane C rig: a real daemon whose only `git` is a test-owned fixture
//! executable (`ARC_GIT_PATH`), a fixture repository under the temporary
//! HOME, agent Worktrees born through built `arcctl exec -- git worktree
//! add`, the start barrier, and the internal limits file
//! (`ARC_SWEEP_LIMITS_FILE`, the explicit daemon configuration).
//!
//! The fixture `git` passes every call through to `/usr/bin/git`, except
//! the revalidation's `git -C <main repository> worktree list` while its
//! fault file names `crash` (the child kills itself with SIGKILL) or `hang`
//! (it becomes a long `sleep`, killed by the daemon at its bound). Discovery
//! lists from the linked Worktree, so it never meets the fault. No product
//! code has a test branch: the fault lives only in this fixture.
#![allow(dead_code)] // Each test uses the subset it needs.
use crate::{
    child_watchdog, instrumentation,
    lab::{self, Lab},
    native,
    sweep_daemon::SweepDaemon,
};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const GIT: &str = "/usr/bin/git";
/// The bound of one validator `git` child, set through the limits file.
pub const TOOL_TIMEOUT_MS: u64 = 400;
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
    /// `ARC_SWEEP_START_BARRIER`.
    pub barrier: PathBuf,
    /// The fixture `git`'s fault file.
    fault: PathBuf,
}

impl Rig {
    /// A daemon with the fixture `git`, the barrier pre-released (every
    /// delete passes it) and the tool timeout in the limits file.
    pub fn start() -> Self {
        let prepared = SweepDaemon::prepare();
        let root = prepared.fixture.root.clone();
        let (barrier, fault, limits) = (
            root.join("barrier"),
            root.join("git-fault"),
            root.join("limits.json"),
        );
        fs::create_dir_all(&barrier).unwrap();
        fs::write(barrier.join("worktree-delete.release"), b"").unwrap();
        fs::write(
            &limits,
            format!(r#"{{"tool_timeout_ms": {TOOL_TIMEOUT_MS}}}"#),
        )
        .unwrap();
        let repo_dir = prepared.home.join("project");
        fs::create_dir_all(&repo_dir).unwrap();
        let repo = fs::canonicalize(&repo_dir).unwrap();
        let script = format!(
            "#!/bin/sh\n\
             fault=$(cat '{fault}' 2>/dev/null)\n\
             if [ \"$1\" = -C ] && [ \"$2\" = '{repo}' ] && [ \"$3 $4\" = 'worktree list' ]; then\n\
             case \"$fault\" in\n\
             crash) kill -9 $$ ;;\n\
             hang) exec /bin/sleep 300 ;;\n\
             esac\n\
             fi\n\
             exec {GIT} \"$@\"\n",
            fault = fault.display(),
            repo = repo.display(),
        );
        let git = prepared.stub("fixture-git", &script);
        let prepared = prepared
            .with_env("ARC_GIT_PATH", git)
            .with_env("ARC_SWEEP_START_BARRIER", &barrier)
            .with_env("ARC_SWEEP_LIMITS_FILE", &limits);
        let lab = Lab::from(prepared);
        lab::repo(
            &lab.daemon.home,
            &repo,
            "target/\n",
            &["src/lib.rs", "README.md"],
        );
        Self {
            lab,
            repo,
            barrier,
            fault,
        }
    }

    pub fn home(&self) -> &Path {
        &self.lab.daemon.home
    }

    /// Set (`Some("crash" | "hang")`) or clear the fixture `git`'s fault.
    pub fn fault(&self, mode: Option<&str>) {
        match mode {
            Some(mode) => fs::write(&self.fault, mode).unwrap(),
            None => {
                let _ = fs::remove_file(&self.fault);
            }
        }
    }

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

    /// An agent Worktree `<home>/<parent>/<name>`: `git worktree add` run
    /// by a tracked job through built `arcctl exec` (a PROVEN birth).
    pub fn agent_worktree(&self, parent: &str, name: &str) -> PathBuf {
        let dir = self.home().join(parent);
        fs::create_dir_all(&dir).unwrap();
        let path = fs::canonicalize(dir).unwrap().join(name);
        let mut args = vec!["exec", "--", GIT];
        args.extend(IDENTITY);
        let (repo, target) = (self.repo.to_str().unwrap(), path.to_str().unwrap());
        args.extend(["-C", repo, "worktree", "add", "-b", name, target]);
        let output = self.arcctl(&args);
        assert!(output.status.success(), "{output:?}");
        assert!(path.join(".git").is_file(), "{path:?}");
        lab::write(&path.join("build/out.bin"), 64 * 1024);
        path
    }

    /// A Worktree made with plain `git` (no managed birth).
    pub fn user_worktree(&self, name: &str) -> PathBuf {
        let dir = self.home().join("wts");
        fs::create_dir_all(&dir).unwrap();
        let path = fs::canonicalize(dir).unwrap().join(name);
        lab::git(
            self.home(),
            &self.repo,
            &["worktree", "add", "-b", name, path.to_str().unwrap()],
        );
        path
    }

    /// The tree and its Git activity `days` old (fixture timestamps).
    pub fn age(&self, worktree: &Path, days: u64) {
        lab::age(worktree, days);
        for name in ["HEAD", "index", "logs/HEAD"] {
            lab::age_git_file(worktree, name, days);
        }
    }

    /// `sweep run --now --kind worktree --json`: the pass result.
    pub fn run(&self) -> Value {
        self.json(&["sweep", "run", "--now", "--kind", "worktree"])["result"].clone()
    }

    /// Re-arm the barrier, start a run and wait until it reaches
    /// `worktree-delete` (after the claim, before revalidation).
    pub fn run_to_barrier(&self) -> std::thread::JoinHandle<Output> {
        for name in ["worktree-delete.release", "worktree-delete.reached"] {
            let _ = fs::remove_file(self.barrier.join(name));
        }
        let mut command =
            self.arcctl_command(&["sweep", "run", "--now", "--kind", "worktree", "--json"]);
        let run =
            std::thread::spawn(move || child_watchdog::output(&mut command, "sweep run").unwrap());
        let reached = self.barrier.join("worktree-delete.reached");
        lab::wait("worktree-delete barrier reached", &mut || reached.exists());
        run
    }

    /// Release the barrier and return the run's result.
    pub fn release(&self, run: std::thread::JoinHandle<Output>) -> Value {
        fs::write(self.barrier.join("worktree-delete.release"), b"").unwrap();
        let output = run.join().unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["result"].clone()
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

    /// The history text line of `path`.
    pub fn line(&self, path: &Path) -> String {
        let suffix = format!("/{}", path.file_name().unwrap().to_str().unwrap());
        let text = self.text(&["sweep", "history", "--kind", "worktree", "--limit", "200"]);
        text.lines()
            .find(|l| l.contains(&format!("{suffix} ")) || l.ends_with(&suffix))
            .unwrap_or_else(|| panic!("no history line for {path:?}: {text}"))
            .to_owned()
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

    /// Stop the daemon, apply `crash` (SQL standing for the state a crash
    /// left on the same database) and start it again with the same
    /// explicit configuration (a restart).
    pub fn restart_after(&mut self, crash: &str) {
        let daemon = &mut self.lab.daemon;
        daemon.stop();
        let mut sqlite = Command::new("/usr/bin/sqlite3");
        sqlite
            .env_clear()
            .args(["-cmd", ".timeout 10000"])
            .arg(&daemon.fixture.database)
            .arg(crash)
            .stdin(Stdio::null());
        instrumentation::forward(&mut sqlite);
        let output = child_watchdog::output(&mut sqlite, "sqlite3 crash state").unwrap();
        assert!(output.status.success(), "{output:?}");
        let _ = fs::remove_file(daemon.fixture.root.join("runtime.json"));
        let mut command = daemon.fixture.command();
        command.env_clear();
        daemon.fixture.configure(&mut command);
        command
            .env("HOME", &daemon.home)
            .env("XDG_CONFIG_HOME", daemon.home.join(".config"))
            .env("PATH", &daemon.path)
            .env(
                "ARC_PLUGINS_SYSTEM_ROOT",
                daemon.fixture.root.join("system"),
            );
        for (name, value) in &daemon.env {
            command.env(name, value);
        }
        instrumentation::forward(&mut command);
        let mut process = native::OwnedChild::new(command.spawn().unwrap());
        daemon.fixture.wait_for(&mut process, "arc-daemon ready.");
        daemon.process = Some(process);
    }

    /// A read-only query of the daemon's database.
    pub fn sql(&self, query: &str) -> String {
        self.lab.sql(query)
    }

    /// The `gc.candidate.revalidated` decisions of the ledger row of
    /// `path`, oldest first: `attempt|decision|reason or code`.
    pub fn decisions(&self, path: &Path) -> Vec<String> {
        self.sql(&format!(
            "SELECT json_extract(a.payload_redacted_json,'$.attempt')||'|'||
                    json_extract(a.payload_redacted_json,'$.decision')||'|'||
                    COALESCE(json_extract(a.payload_redacted_json,'$.reason'),
                             json_extract(a.payload_redacted_json,'$.code'),'')
             FROM audit_events a JOIN gc_operations g ON a.entity_id=g.id
             JOIN resource_objects r ON r.id=g.resource_id
             WHERE r.canonical_path='{}' AND a.event_type='gc.candidate.revalidated'
             ORDER BY a.rowid",
            path.display()
        ))
        .lines()
        .map(str::to_owned)
        .collect()
    }

    /// The `gc.*` audit event types of the ledger row of `path`.
    pub fn audit(&self, path: &Path) -> Vec<String> {
        self.sql(&format!(
            "SELECT a.event_type FROM audit_events a JOIN gc_operations g ON a.entity_id=g.id
             JOIN resource_objects r ON r.id=g.resource_id
             WHERE r.canonical_path='{}' AND a.event_type LIKE 'gc.%' ORDER BY a.rowid",
            path.display()
        ))
        .lines()
        .map(str::to_owned)
        .collect()
    }
}

/// Restores a directory's mode on drop, so a failed test still cleans up.
pub struct Mode(pub PathBuf);
impl Mode {
    pub fn lock(path: &Path) -> Self {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        Self(path.to_path_buf())
    }
}
impl Drop for Mode {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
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
