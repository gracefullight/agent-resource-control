//! The Lane B rig: a [`PolicyDaemon`] (`arc-pressure-daemon-fixture`, whose
//! only injected inputs are native samples) and jobs run through built
//! `arcctl exec -- <tool>` with explicit environment claims. Every tool on
//! the fixture PATH is the same stub: it records its start, optionally waits
//! for the test's release file, records its end and exits 0, so a signalled
//! child would show as a failed `arcctl`. Every wait polls observed state
//! (`policy_daemon::eventually`, 60 s diagnostic watchdog); each `arcctl`
//! wrapper is owned and killed with its process group on drop.
use crate::{
    child_watchdog::Owned,
    instrumentation,
    policy_daemon::{eventually, Mode, PolicyDaemon},
};
use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

const STUB: &str = "#!/bin/sh
echo \"$ARC_T_NAME\" >> \"$HOME/starts\"
if [ -n \"$ARC_T_HOLD\" ]; then
  : > \"$ARC_T_HOLD.ready\"
  while [ ! -e \"$ARC_T_HOLD\" ]; do sleep 0.01; done
fi
echo \"$ARC_T_NAME\" >> \"$HOME/ends\"
exit 0
";

pub const HIGH_DISK_IO: u64 = 2 * 1024 * 1024 * 1024;

pub struct Rig {
    pub daemon: PolicyDaemon,
}

pub struct Job {
    owned: Owned,
    pub id: String,
    pub name: String,
    hold: Option<PathBuf>,
    stdout: PathBuf,
    stderr: PathBuf,
}

/// One finished `arcctl exec`: its success and both output streams.
pub struct Finished {
    pub success: bool,
    pub output: String,
}

impl Rig {
    pub fn start(env: &[(&str, &str)]) -> Self {
        let mut prepared = PolicyDaemon::prepare(Mode::Pressure);
        for (name, value) in env {
            prepared = prepared.with_env(name, value);
        }
        for tool in ["cargo", "go", "vite", "xcodebuild"] {
            prepared.stub(tool, STUB);
        }
        Self {
            daemon: prepared.start(),
        }
    }

    fn scalar(&self, sql: &str) -> Value {
        self.daemon
            .rows(sql)
            .first()
            .and_then(|row| row.as_object()?.values().next().cloned())
            .unwrap_or(Value::Null)
    }

    /// `arcctl exec -- <argv>` with `env` added to the cleared environment;
    /// `hold` keeps the child running until [`Self::release`]. Returns once
    /// the job is recorded.
    pub fn spawn(&self, name: &str, argv: &[&str], env: &[(&str, &str)], hold: bool) -> Job {
        let root = &self.daemon.fixture.root;
        let hold = hold.then(|| root.join(format!("release-{name}")));
        let (stdout, stderr) = (
            root.join(format!("{name}.stdout")),
            root.join(format!("{name}.stderr")),
        );
        let before = self.scalar("SELECT count(*) FROM jobs").as_u64().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &self.daemon.home)
            .env("PATH", &self.daemon.path)
            .env(arc_core::ARC_SOCKET_PATH, &self.daemon.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &self.daemon.fixture.database)
            .env("ARC_T_NAME", name)
            .env("ARC_T_HOLD", hold.as_deref().unwrap_or("".as_ref()))
            .envs(env.iter().copied())
            .current_dir(&self.daemon.home)
            .args(["exec", "--"])
            .args(argv)
            .stdin(std::process::Stdio::null())
            .stdout(fs::File::create(&stdout).unwrap())
            .stderr(fs::File::create(&stderr).unwrap());
        instrumentation::forward(&mut command);
        let mut owned = Owned::spawn(&mut command).unwrap();
        eventually(
            &format!("job {name} is recorded"),
            || {
                // A wrapper that exits without a job row is a test failure
                // to report with its output, not a 60 s watchdog.
                if let Some(status) = owned.child.try_wait().unwrap() {
                    // A no-hold stub may record its row and exit within one
                    // poll interval: re-read once before reporting it.
                    let count = self.scalar("SELECT count(*) FROM jobs").as_u64().unwrap();
                    if count > before {
                        return count;
                    }
                    panic!(
                        "arcctl exec {name} exited {status} without a job: {}{}",
                        fs::read_to_string(&stdout).unwrap_or_default(),
                        fs::read_to_string(&stderr).unwrap_or_default()
                    );
                }
                self.scalar("SELECT count(*) FROM jobs").as_u64().unwrap()
            },
            |n| *n > before,
        );
        let id = self.scalar("SELECT id FROM jobs ORDER BY rowid DESC LIMIT 1");
        Job {
            owned,
            id: id.as_str().unwrap().to_owned(),
            name: name.to_owned(),
            hold,
            stdout,
            stderr,
        }
    }

    /// Wait until the held job's child runs and its entry is RUNNING.
    pub fn running(&self, job: &Job) {
        let ready = job
            .hold
            .as_ref()
            .expect("a held job")
            .with_extension("ready");
        eventually(
            &format!("{} child ready", job.name),
            || ready.exists(),
            |r| *r,
        );
        self.wait_state(job, "RUNNING");
    }

    pub fn release(&self, job: &Job) {
        fs::write(job.hold.as_ref().expect("a held job"), "").unwrap();
    }

    /// Wait for the wrapper to exit (60 s watchdog).
    pub fn finish(&self, mut job: Job) -> Finished {
        let status = job
            .owned
            .wait(&format!("arcctl exec {}", job.name))
            .unwrap();
        let output =
            fs::read_to_string(&job.stdout).unwrap() + &fs::read_to_string(&job.stderr).unwrap();
        Finished {
            success: status.success(),
            output,
        }
    }

    pub fn state(&self, job: &Job) -> Value {
        self.scalar(&format!(
            "SELECT state FROM traffic_entries WHERE job_id='{}'",
            job.id
        ))
    }

    pub fn wait_state(&self, job: &Job, state: &str) {
        eventually(
            &format!("{} is {state}", job.name),
            || self.state(job),
            |s| s == state,
        );
    }

    /// `(decision, reason_code)` of every recorded decision of `job`.
    pub fn decisions(&self, job: &Job) -> Vec<(String, String)> {
        self.daemon
            .rows(&format!(
                "SELECT decision, reason_code FROM policy_decisions WHERE job_id='{}' ORDER BY rowid",
                job.id
            ))
            .into_iter()
            .map(|row| {
                (
                    row["decision"].as_str().unwrap().to_owned(),
                    row["reason_code"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    /// Wait for a recorded decision `(kind, reason)` of `job`.
    pub fn wait_decision(&self, job: &Job, kind: &str, reason: &str) {
        eventually(
            &format!("decision {kind}/{reason} of {}", job.name),
            || self.decisions(job),
            |all| all.iter().any(|(k, r)| k == kind && r == reason),
        );
    }

    /// How many times the stub of `name` started (or ended).
    pub fn count(&self, file: &str, name: &str) -> usize {
        fs::read_to_string(self.daemon.home.join(file))
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == name)
            .count()
    }

    pub fn permits(&self, job: &Job) -> u64 {
        self.scalar(&format!(
            "SELECT count(*) FROM permits WHERE job_id='{}'",
            job.id
        ))
        .as_u64()
        .unwrap()
    }

    /// `kind:display_key` of every recorded claim of `job`.
    pub fn claims(&self, job: &Job) -> Vec<String> {
        self.daemon
            .rows(&format!(
                "SELECT kind || ':' || display_key AS claim FROM job_resource_claims
                 WHERE job_id='{}' ORDER BY kind, display_key",
                job.id
            ))
            .into_iter()
            .map(|row| row["claim"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The payload of the `resource_conflict` audit row(s) of `job`.
    pub fn conflict_audits(&self, job: &Job) -> Vec<Value> {
        self.daemon
            .rows(&format!(
                "SELECT payload_redacted_json AS p FROM audit_events
                 WHERE event_type='job.queued' AND entity_id='{}'
                   AND json_extract(payload_redacted_json,'$.reason')='resource_conflict'",
                job.id
            ))
            .into_iter()
            .map(|row| serde_json::from_str(row["p"].as_str().unwrap()).unwrap())
            .collect()
    }

    /// Inject a disk I/O rate and wait until the sampler has measured it: a
    /// sample started after the write is published two sequences later.
    pub fn set_disk_io(&self, bytes_per_sec: u64) {
        self.daemon.set_disk_io(bytes_per_sec);
        let sequence = || {
            self.daemon.json(&["meter", "snapshot"])["sequence"]
                .as_u64()
                .unwrap()
        };
        let start = sequence();
        eventually("two Meter samples after the injection", sequence, |s| {
            *s >= start + 2
        });
    }

    /// Every byte the daemon stored (database and WAL), for secret scans.
    pub fn stored_bytes(&self) -> Vec<u8> {
        let database = self.daemon.database();
        let mut bytes = fs::read(database).unwrap();
        let mut wal = database.as_os_str().to_owned();
        wal.push("-wal");
        bytes.extend(fs::read(PathBuf::from(wal)).unwrap_or_default());
        bytes
    }
}

/// `true` when `haystack` contains `needle` as bytes.
pub fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}
