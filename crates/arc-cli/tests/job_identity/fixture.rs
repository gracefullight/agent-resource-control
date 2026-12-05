//! Lane A fixtures: a fixture git repository, the offline test runner and
//! background `arcctl exec` callers against the real daemon of
//! `policy_daemon.rs`.
//!
//! Every git and `arcctl` process gets a cleared environment, the fixture's
//! temporary HOME, an explicit PATH, `GIT_CONFIG_NOSYSTEM=1`,
//! `GIT_CONFIG_GLOBAL=/dev/null` and the explicit git executable
//! (`ARC_GIT_EXECUTABLE`); `arcctl` also gets LLVM_PROFILE_FILE through the
//! shared helper. A background caller runs in its own session (no
//! controlling terminal, stdin `/dev/null` unless a test pipes it), owns its
//! own pipes, is waited on with a 60 s diagnostic watchdog and is killed and
//! reaped on drop on every exit path.
use crate::policy_daemon::{eventually, PolicyDaemon};
use std::{
    fs,
    io::Read,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// The offline test runner, installed as `cargo`. It records one line per
/// start (`$*`), writes one line to each stream, waits while
/// `$HOME/gate.<args>.hold` exists until `$HOME/gate.<args>.open` appears
/// (its own 60 s watchdog exits 99), then writes a tail and exits 17.
pub const RUNNER: &str = "#!/bin/sh
echo \"$*\" >> \"$HOME/starts\"
printf 'out:%s\\n' \"$*\"
printf 'err:%s\\n' \"$*\" >&2
gate=\"$HOME/gate.$(echo \"$*\" | tr ' ' '_')\"
if [ -e \"$gate.hold\" ]; then
  n=0
  while [ ! -e \"$gate.open\" ]; do
    n=$((n + 1))
    if [ \"$n\" -gt 6000 ]; then exit 99; fi
    sleep 0.01
  done
fi
printf 'done-stdout'
printf 'done-stderr' >&2
exit 17
";

/// The explicit git executable of every fixture.
pub fn git() -> PathBuf {
    ["/usr/bin/git", "/opt/homebrew/bin/git"]
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .expect("a git executable at /usr/bin/git or /opt/homebrew/bin/git")
}

pub struct Scenario {
    pub daemon: PolicyDaemon,
    pub repo: PathBuf,
}

impl Scenario {
    /// A real daemon (optionally with an explicit tuning file), the runner
    /// stub and a committed fixture repository at `$HOME/repo`.
    pub fn start(tuning: Option<serde_json::Value>) -> Self {
        let mut daemon = PolicyDaemon::prepare(crate::policy_daemon::Mode::Production);
        if let Some(tuning) = tuning {
            daemon = daemon.with_tuning(&tuning);
        }
        let daemon = daemon.start();
        daemon.stub("cargo", RUNNER);
        let repo = daemon.home.join("repo");
        fs::create_dir_all(&repo).unwrap();
        let scenario = Self { daemon, repo };
        scenario.git(&["-c", "init.defaultBranch=main", "init", "-q"]);
        fs::write(scenario.repo.join("a.txt"), "one\n").unwrap();
        scenario.git(&["add", "a.txt"]);
        scenario.git(&[
            "-c",
            "user.name=arc",
            "-c",
            "user.email=arc@example.invalid",
            "commit",
            "-q",
            "-m",
            "init",
        ]);
        scenario
    }

    fn git(&self, args: &[&str]) {
        let mut command = Command::new(git());
        command
            .env_clear()
            .env("HOME", &self.daemon.home)
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .current_dir(&self.repo)
            .args(args);
        let output = crate::child_watchdog::output(&mut command, "git").unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    }

    /// A working-tree change: a later job sees another source tree.
    pub fn change_tree(&self) {
        fs::write(self.repo.join("a.txt"), "two\n").unwrap();
    }

    /// Make the runner started with `args` wait at its gate.
    pub fn hold(&self, args: &str) {
        fs::write(self.gate(args, "hold"), "").unwrap();
    }

    pub fn open(&self, args: &str) {
        fs::write(self.gate(args, "open"), "").unwrap();
    }

    fn gate(&self, args: &str, suffix: &str) -> PathBuf {
        let name = args.replace(' ', "_");
        self.daemon.home.join(format!("gate.{name}.{suffix}"))
    }

    /// Every runner start so far, one entry per child.
    pub fn starts(&self) -> Vec<String> {
        fs::read_to_string(self.daemon.home.join("starts"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn await_starts(&self, expected: &[&str]) {
        eventually(
            "the runner starts",
            || self.starts(),
            |starts| starts == expected,
        );
    }

    /// `arcctl exec -- cargo <args>` in the fixture repository.
    pub fn exec(&self, args: &str, stdin: Stdio) -> Background {
        let mut argv = vec!["exec", "--", "cargo"];
        argv.extend(args.split(' '));
        let mut command = self.daemon.arcctl_command(&argv);
        command
            .current_dir(&self.repo)
            .env("ARC_GIT_EXECUTABLE", git())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .stdin(stdin);
        // SAFETY: setsid is async-signal-safe and touches only the child.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Background::spawn(command, args)
    }

    pub fn rows(&self, sql: &str) -> Vec<serde_json::Value> {
        self.daemon.rows(sql)
    }

    /// The jobs in a traffic state, in queue order.
    pub fn jobs_in(&self, state: &str) -> Vec<String> {
        self.rows(&format!(
            "SELECT job_id FROM traffic_entries WHERE state='{state}' ORDER BY sequence"
        ))
        .iter()
        .map(|row| row["job_id"].as_str().unwrap().to_owned())
        .collect()
    }

    /// Wait for `count` jobs in `state`; their IDs in queue order.
    pub fn await_jobs_in(&self, state: &str, count: usize) -> Vec<String> {
        eventually(
            &format!("{count} {state} jobs"),
            || self.jobs_in(state),
            |jobs| jobs.len() == count,
        )
    }

    /// The raw decision reasons recorded for one job.
    pub fn reasons(&self, job: &str) -> Vec<String> {
        self.rows(&format!(
            "SELECT reason_code FROM policy_decisions WHERE job_id='{job}' ORDER BY rowid"
        ))
        .iter()
        .map(|row| row["reason_code"].as_str().unwrap().to_owned())
        .collect()
    }

    pub fn spool_dir(&self, job: &str) -> PathBuf {
        self.daemon
            .database()
            .parent()
            .unwrap()
            .join("spools")
            .join(job)
    }
}

/// One background `arcctl` caller with its own stdout and stderr pipes.
pub struct Background {
    child: Option<Child>,
    label: String,
    stdout: Option<JoinHandle<Vec<u8>>>,
    stderr: Option<JoinHandle<Vec<u8>>>,
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> Option<JoinHandle<Vec<u8>>> {
    let mut pipe = pipe?;
    Some(std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        bytes
    }))
}

impl Background {
    fn spawn(mut command: Command, label: &str) -> Self {
        let mut child = command.spawn().unwrap();
        let (stdout, stderr) = (drain(child.stdout.take()), drain(child.stderr.take()));
        Self {
            child: Some(child),
            label: label.to_owned(),
            stdout,
            stderr,
        }
    }

    pub fn running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| child.try_wait().unwrap().is_none())
    }

    /// Interrupt the caller as a terminal's Ctrl-C would (SIGINT).
    pub fn interrupt(&self) {
        let pid = self.child.as_ref().unwrap().id() as i32;
        // SAFETY: the PID is this fixture's own unreaped child.
        assert_eq!(unsafe { libc::kill(pid, libc::SIGINT) }, 0);
    }

    /// Wait for exit and both streams' end, with a 60 s watchdog.
    pub fn wait(mut self) -> Output {
        let deadline = Instant::now() + Duration::from_secs(60);
        let status = loop {
            if let Some(status) = self.child.as_mut().unwrap().try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "watchdog: arcctl exec -- cargo {} did not exit within 60 s",
                self.label
            );
            std::thread::sleep(Duration::from_millis(2));
        };
        self.child = None;
        Output {
            status,
            stdout: self.stdout.take().unwrap().join().unwrap(),
            stderr: self.stderr.take().unwrap().join().unwrap(),
        }
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            // The caller leads its own session and process group.
            unsafe { libc::killpg(child.id() as i32, libc::SIGKILL) };
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The stream text, for assertions and diagnostics.
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[allow(dead_code)]
pub fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}
