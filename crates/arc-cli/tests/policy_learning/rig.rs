//! The Lane A rig: a [`PolicyDaemon`] with the explicit tuning file and the
//! fastest valid active Meter cadence, and jobs run through built `arcctl
//! exec -- cargo build|test|clippy` in a project folder under the temporary
//! HOME. The fixture `cargo` on PATH execs the offline load child
//! (`arc-load-fixture`), which keeps a known amount of memory resident,
//! burns CPU and, when held, waits for the test's release file.
//!
//! Every wait polls observed rows (`policy_daemon::eventually`, 60 s
//! diagnostic watchdog); nothing is asserted from elapsed time. Each
//! `arcctl` wrapper is owned and killed with its process group on drop.
use crate::{
    child_watchdog::Owned,
    instrumentation,
    policy_daemon::{eventually, Mode, PolicyDaemon},
};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
};

pub const MIB: u64 = 1024 * 1024;

pub const GIB: u64 = 1024 * MIB;

pub const EWMA_ALPHA: f64 = 0.3;

/// How [`Rig::wait_decision`] names a wrapper that failed open.
pub const FAILED_OPEN: &str = "a queued wrapper failed open (TRACKING_UNCERTAIN)";

/// The fixture build tool: every `cargo` verb runs the load child.
const CARGO: &str = "#!/bin/sh
exec \"$LOAD_FIXTURE\" \"$LOAD_RSS\" \"$LOAD_CPU\" \"$LOAD_READY\" \"$LOAD_RELEASE\" \"$LOAD_HOLDERS\"
";

/// Internal thresholds, set only through `ARC_POLICY_TUNING_FILE`: two
/// samples and confidence 0.6 make a signature confident.
pub fn tuning() -> Value {
    json!({"min_samples": 2, "confidence_threshold": 0.6, "ewma_alpha": EWMA_ALPHA,
           "exploration_budget": 0})
}

pub struct Rig {
    pub daemon: PolicyDaemon,
    /// The project folder of every job unless [`Spawn::other`].
    pub project: PathBuf,
    /// A second project: its jobs have other workload signatures.
    pub other: PathBuf,
    runs: u32,
}

/// What one `arcctl exec` runs.
#[derive(Debug, Clone, Copy)]
pub struct Spawn<'a> {
    pub verb: &'a str,
    pub rss: u64,
    pub hold: bool,
    pub cpu_millis: u64,
    pub holders: u32,
    pub other: bool,
}

impl<'a> Spawn<'a> {
    pub fn new(verb: &'a str, rss: u64, hold: bool) -> Self {
        Self {
            verb,
            rss,
            hold,
            cpu_millis: 20,
            holders: 0,
            other: false,
        }
    }
}

pub struct Run {
    owned: Owned,
    pub job: String,
    ready: PathBuf,
    release: PathBuf,
    /// The wrapper's stderr (its notices), named by every failure.
    stderr: PathBuf,
}

impl Rig {
    pub fn start(mode: Mode, env: &[(&str, &str)]) -> Self {
        let mut prepared = PolicyDaemon::prepare(mode)
            .with_tuning(&tuning())
            .with_env("ARC_METER_ACTIVE_1S", "1");
        for (name, value) in env {
            prepared = prepared.with_env(name, value);
        }
        prepared.stub("cargo", CARGO);
        let daemon = prepared.start();
        let folder = |name: &str| {
            let path = daemon.home.join(name);
            fs::create_dir_all(&path).unwrap();
            fs::canonicalize(path).unwrap()
        };
        let (project, other) = (folder("project"), folder("other"));
        Self {
            daemon,
            project,
            other,
            runs: 0,
        }
    }

    pub fn switch(&self, key: &str, on: bool) {
        let set = self
            .daemon
            .arcctl(&["switch", "set", key, if on { "on" } else { "off" }]);
        assert!(set.status.success(), "{set:?}");
        assert_eq!(self.daemon.json(&["switch", "get", key])["enabled"], on);
    }

    fn scalar(&self, sql: &str) -> Value {
        let rows = self.daemon.rows(sql);
        rows.first()
            .and_then(|row| row.as_object()?.values().next().cloned())
            .unwrap_or(Value::Null)
    }

    /// `arcctl exec -- cargo <verb>` keeping `rss` bytes resident; `hold`
    /// keeps the child running until [`Run::release`]. Returns once the job
    /// is recorded.
    pub fn spawn(&mut self, verb: &str, rss: u64, hold: bool) -> Run {
        self.spawn_with(Spawn::new(verb, rss, hold))
    }

    /// [`Self::spawn`] in full: a held child forks `holders` processes
    /// sharing its `rss` pages (the job tree's summed RSS is
    /// `(holders + 1) * rss`); `other` runs in the second project.
    pub fn spawn_with(&mut self, spec: Spawn<'_>) -> Run {
        let Spawn {
            verb,
            rss,
            hold,
            cpu_millis,
            holders,
            other,
        } = spec;
        self.runs += 1;
        let root = self.daemon.fixture.root.clone();
        let ready = root.join(format!("ready-{}", self.runs));
        let release = root.join(format!("release-{}", self.runs));
        let stderr = root.join(format!("stderr-{}", self.runs));
        let before = self.scalar("SELECT count(*) FROM jobs");
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &self.daemon.home)
            .env("XDG_CONFIG_HOME", self.daemon.home.join(".config"))
            .env("PATH", &self.daemon.path)
            .env(arc_core::ARC_SOCKET_PATH, &self.daemon.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &self.daemon.fixture.database)
            .env("LOAD_FIXTURE", env!("CARGO_BIN_EXE_arc-load-fixture"))
            .env("LOAD_RSS", rss.to_string())
            .env("LOAD_CPU", cpu_millis.to_string())
            .env("LOAD_HOLDERS", holders.to_string())
            .env(
                "LOAD_READY",
                if hold { ready.as_os_str() } else { "".as_ref() },
            )
            .env(
                "LOAD_RELEASE",
                if hold {
                    release.as_os_str()
                } else {
                    "".as_ref()
                },
            )
            .current_dir(if other { &self.other } else { &self.project })
            .args(["exec", "--", "cargo", verb])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(&stderr).unwrap());
        instrumentation::forward(&mut command);
        let mut owned = Owned::spawn(&mut command).unwrap();
        let count = before.as_u64().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while self.scalar("SELECT count(*) FROM jobs").as_u64().unwrap() <= count {
            let exited = owned.child.try_wait().unwrap();
            assert!(
                exited.is_none() && std::time::Instant::now() < deadline,
                "watchdog: the job of run {} is not recorded (wrapper exit {exited:?}); stderr: {}",
                self.runs,
                fs::read_to_string(&stderr).unwrap_or_default()
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let job = self.scalar("SELECT id FROM jobs ORDER BY rowid DESC LIMIT 1");
        Run {
            owned,
            job: job.as_str().unwrap().to_owned(),
            ready,
            release,
            stderr,
        }
    }

    /// The job's highest sampled tree RSS so far, if any.
    pub fn peak(&self, job: &str) -> Option<u64> {
        self.scalar(&format!(
            "SELECT json_extract(process_tree_json,'$.memory_peak_bytes.value')
             FROM job_meter_summaries WHERE job_id='{job}'"
        ))
        .as_u64()
    }

    /// Wait until the held `run` has its memory resident and the Meter
    /// sampled at least `rss` bytes of its tree.
    pub fn wait_sampled(&self, run: &Run, rss: u64) {
        eventually("the child is ready", || run.ready.exists(), |r| *r);
        eventually(
            "the job's tree RSS is sampled",
            || self.peak(&run.job),
            |peak| peak.is_some_and(|p| p >= rss),
        );
    }

    /// One held job of `verb`, released once sampled; returns its job id.
    pub fn run_sampled(&mut self, verb: &str, rss: u64) -> String {
        let run = self.spawn(verb, rss, true);
        self.wait_sampled(&run, rss);
        run.release();
        run.finish()
    }

    /// The ACTIVE or RELEASED permit `{memory, cpu, state}` of `job`.
    pub fn permit(&self, job: &str) -> Value {
        self.daemon
            .rows(&format!(
                "SELECT memory_bytes_est AS memory,cpu_millis_est AS cpu,state
                 FROM permits WHERE job_id='{job}'"
            ))
            .pop()
            .unwrap_or(Value::Null)
    }

    /// `[decision, reason_code, evidence]` of every recorded decision of `job`.
    pub fn decisions(&self, job: &str) -> Vec<(String, String, Value)> {
        self.daemon
            .rows(&format!(
                "SELECT decision,reason_code,learned_evidence_json AS evidence
                 FROM policy_decisions WHERE job_id='{job}' ORDER BY rowid"
            ))
            .into_iter()
            .map(|row| {
                let evidence = row["evidence"]
                    .as_str()
                    .map_or(Value::Null, |e| serde_json::from_str(e).unwrap());
                (
                    row["decision"].as_str().unwrap().to_owned(),
                    row["reason_code"].as_str().unwrap().to_owned(),
                    evidence,
                )
            })
            .collect()
    }

    /// Wait for a decision `(kind, reason)` of `job`; returns its evidence.
    /// The 60 s watchdog names the decisions and the queue and permit rows,
    /// so a stalled admission shows which permit still holds the window.
    ///
    /// A queued wrapper whose poll the daemon cannot answer within the
    /// wrapper's 1.8 s exchange deadline fails open by design: it prints
    /// `TRACKING_UNCERTAIN`, runs the command unmanaged and never polls
    /// again, so no later decision of its job can be recorded. That notice
    /// ends the wait at once ([`FAILED_OPEN`]) instead of after the watchdog.
    pub fn wait_decision(&self, job: &str, kind: &str, reason: &str) -> Value {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            let all = self.decisions(job);
            if let Some((_, _, evidence)) =
                all.into_iter().find(|(k, r, _)| k == kind && r == reason)
            {
                return evidence;
            }
            let notices = self.notices();
            let failed_open = notices.iter().any(|n| n.contains("TRACKING_UNCERTAIN"));
            if failed_open || std::time::Instant::now() >= deadline {
                let state = self.daemon.rows(
                    "SELECT t.job_id,t.state AS entry,j.state AS job,j.job_class,p.state AS permit,
                            p.memory_bytes_est AS memory
                     FROM traffic_entries t JOIN jobs j ON j.id=t.job_id
                     LEFT JOIN permits p ON p.job_id=t.job_id ORDER BY t.sequence",
                );
                let cause = if failed_open {
                    FAILED_OPEN
                } else {
                    "watchdog: not observed within 60 s"
                };
                panic!(
                    "{cause}: decision {kind}/{reason} of {job}; decisions: {:?}; \
                     queue and permits: {state:?}; wrapper notices: {notices:?}",
                    self.decisions(job)
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Every wrapper's nonempty stderr so far, labelled by run.
    pub fn notices(&self) -> Vec<String> {
        (1..=self.runs)
            .filter_map(|run| {
                let path = self.daemon.fixture.root.join(format!("stderr-{run}"));
                let text = fs::read_to_string(path).ok()?;
                (!text.is_empty()).then(|| format!("run {run}: {text}"))
            })
            .collect()
    }

    /// The statistics row of one signature key (`Null` when none).
    pub fn stats(&self, key: &str) -> Value {
        self.daemon
            .rows(&format!(
                "SELECT * FROM policy_learning_stats WHERE signature_key='{key}'"
            ))
            .pop()
            .unwrap_or(Value::Null)
    }

    /// The signature key of the only statistics row of `class` so far.
    pub fn only_key(&self, class: &str) -> String {
        let rows = self.daemon.rows(&format!(
            "SELECT signature_key FROM policy_learning_stats WHERE job_class='{class}'"
        ));
        assert_eq!(rows.len(), 1, "{rows:?}");
        rows[0]["signature_key"].as_str().unwrap().to_owned()
    }

    pub fn wait_samples(&self, key: &str, samples: u64) -> Value {
        eventually(
            &format!("{key} statistics with {samples} samples"),
            || self.stats(key),
            |row| row["sample_count"].as_u64() == Some(samples),
        )
    }

    /// The prediction-error row of `job`.
    pub fn error(&self, job: &str) -> Value {
        self.daemon
            .rows(&format!(
                "SELECT * FROM policy_prediction_errors WHERE job_id='{job}'"
            ))
            .pop()
            .unwrap_or(Value::Null)
    }

    /// Wait for the terminal tree to incorporate waited usage and for the
    /// prediction-error row to reflect those same measured costs.
    pub fn wait_terminal_error(&self, job: &str) -> Value {
        eventually(
            &format!("final waited CPU in the prediction error of {job}"),
            || {
                self.daemon.rows(&format!(
                    "SELECT e.*, json_extract(s.process_tree_json,'$.cpu_core_seconds.value') AS tree_cpu
                     FROM job_meter_summaries s JOIN policy_prediction_errors e USING (job_id)
                     WHERE s.job_id='{job}'
                       AND json_extract(s.process_tree_json,'$.terminal')=1
                       AND json_extract(s.process_tree_json,'$.waited_cpu_core_seconds.value') IS NOT NULL"
                )).pop().unwrap_or(Value::Null)
            },
            |row| match (
                row["actual_cpu_core_seconds"].as_f64(),
                row["tree_cpu"].as_f64(),
            ) {
                (Some(actual), Some(tree)) => (actual - tree).abs() < 1e-9,
                _ => false,
            },
        )
    }

    /// `{reason, evidence}` of every learned `policy.changed` audit row.
    pub fn audits(&self) -> Vec<Value> {
        self.daemon
            .rows(
                "SELECT payload_redacted_json AS payload FROM audit_events
                 WHERE event_type='POLICY_LEARNED_CHANGED' ORDER BY rowid",
            )
            .into_iter()
            .map(|row| serde_json::from_str(row["payload"].as_str().unwrap()).unwrap())
            .collect()
    }

    pub fn state(&self, job: &str) -> String {
        self.scalar(&format!("SELECT state FROM jobs WHERE id='{job}'"))
            .as_str()
            .unwrap()
            .to_owned()
    }
}

impl Run {
    pub fn release(&self) {
        fs::write(&self.release, b"go").unwrap();
    }

    /// Wait for the wrapper; the child must have run to its normal end
    /// (`done`, exit 0): it was never signalled.
    pub fn finish(mut self) -> String {
        let status = self.owned.wait("arcctl exec cargo").unwrap();
        let mut stdout = String::new();
        if let Some(mut pipe) = self.owned.child.stdout.take() {
            pipe.read_to_string(&mut stdout).unwrap();
        }
        let stderr = fs::read_to_string(&self.stderr).unwrap_or_default();
        assert!(
            status.success(),
            "{} exited {status:?}; stderr: {stderr}",
            self.job
        );
        assert_eq!(stdout.trim(), "done", "{}; stderr: {stderr}", self.job);
        self.job.clone()
    }
}
