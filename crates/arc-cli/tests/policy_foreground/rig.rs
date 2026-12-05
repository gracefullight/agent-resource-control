//! The Lane A rig: a [`PolicyDaemon`] (explicit tuning file, fastest valid
//! active Meter cadence) and jobs run through built `arcctl exec -- cargo
//! build|test|clippy` (or `-- tsc --noEmit`, a Typecheck), or the installed
//! hook's `arcctl hook-exec --arc-vendor <id> -- cargo ...` route for agent
//! jobs, each in its own session with or without a real controlling
//! terminal ([`Terminal`]). The fixture `cargo` (and `tsc`) on PATH appends
//! one line to the start marker and execs the offline load child
//! (`arc-load-fixture`), which holds until the test releases it when held.
//!
//! Every wait polls observed rows ([`eventually`], 60 s diagnostic
//! watchdog); nothing is asserted from elapsed time. Each wrapper
//! is killed with its session on drop; the daemon fixture removes its
//! directory on drop.
pub use super::query::eventually;
use super::{
    query::Query,
    terminal::{Session, Terminal},
};
use crate::{
    instrumentation,
    policy_daemon::{Mode, PolicyDaemon},
};
use serde_json::Value;
use std::{
    cell::RefCell,
    fs,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub const MIB: u64 = 1024 * 1024;

const CARGO: &str = "#!/bin/sh
echo start >> \"$LOAD_STARTS\"
exec \"$LOAD_FIXTURE\" \"$LOAD_RSS\" \"$LOAD_CPU\" \"$LOAD_READY\" \"$LOAD_RELEASE\" 0
";

pub struct Rig {
    /// Dropped (killed) before the daemon fixture removes its directory.
    query: RefCell<Query>,
    pub daemon: PolicyDaemon,
    starts: PathBuf,
    runs: u32,
    /// The `jobs.rowid` of the newest job a wrapper of this rig recorded.
    last_job: u64,
}

/// What one wrapper runs.
#[derive(Debug, Clone, Copy)]
pub struct Spawn<'a> {
    /// The tool on PATH (`cargo` or `tsc`) and its one argument.
    pub program: &'a str,
    pub verb: &'a str,
    pub project: &'a str,
    pub hold: bool,
    pub terminal: Terminal,
    /// The installed hook's vendor id: an agent job.
    pub vendor: Option<&'a str>,
}

impl<'a> Spawn<'a> {
    pub fn new(verb: &'a str, project: &'a str) -> Self {
        Self {
            program: "cargo",
            verb,
            project,
            hold: true,
            terminal: Terminal::None,
            vendor: None,
        }
    }
    /// `tsc --noEmit`: a Typecheck, a class of its own beside Lint.
    pub fn typecheck(project: &'a str) -> Self {
        Self {
            program: "tsc",
            ..Self::new("--noEmit", project)
        }
    }
    pub fn terminal(self, terminal: Terminal) -> Self {
        Self { terminal, ..self }
    }
    pub fn agent(self, vendor: &'a str) -> Self {
        Self {
            vendor: Some(vendor),
            ..self
        }
    }
    pub fn unheld(self) -> Self {
        Self {
            hold: false,
            ..self
        }
    }
}

pub struct Run {
    session: Session,
    pub job: String,
    ready: PathBuf,
    release: PathBuf,
}

impl Rig {
    pub fn start(mode: Mode, tuning: &Value, env: &[(&str, &str)]) -> Self {
        let mut prepared = PolicyDaemon::prepare(mode)
            .with_tuning(tuning)
            .with_env("ARC_METER_ACTIVE_1S", "1");
        for (name, value) in env {
            prepared = prepared.with_env(name, value);
        }
        prepared.stub("cargo", CARGO);
        prepared.stub("tsc", CARGO);
        let daemon = prepared.start();
        let starts = daemon.fixture.root.join("starts");
        fs::write(&starts, "").unwrap();
        let query = Query::open(daemon.database(), daemon.fixture.root.join("sqlite3.err"));
        Self {
            query: RefCell::new(query),
            daemon,
            starts,
            runs: 0,
            last_job: 0,
        }
    }

    pub fn switch(&self, key: &str, on: bool) {
        let set = self
            .daemon
            .arcctl(&["switch", "set", key, if on { "on" } else { "off" }]);
        assert!(set.status.success(), "{set:?}");
        assert_eq!(self.daemon.json(&["switch", "get", key])["enabled"], on);
    }

    /// Rows of a read-only SQL query on the rig's open reader.
    pub fn rows(&self, sql: &str) -> Vec<Value> {
        self.query.borrow_mut().rows(sql)
    }

    pub fn scalar(&self, sql: &str) -> Value {
        let rows = self.rows(sql);
        rows.first()
            .and_then(|row| row.as_object()?.values().next().cloned())
            .unwrap_or(Value::Null)
    }

    /// Child starts recorded by the fixture `cargo`.
    pub fn starts(&self) -> usize {
        fs::read_to_string(&self.starts).unwrap().lines().count()
    }

    /// Start one wrapper; returns once its job is recorded.
    pub fn spawn(&mut self, spec: Spawn<'_>) -> Run {
        self.runs += 1;
        let root = self.daemon.fixture.root.clone();
        let ready = root.join(format!("ready-{}", self.runs));
        let release = root.join(format!("release-{}", self.runs));
        let project = self.daemon.home.join(spec.project);
        fs::create_dir_all(&project).unwrap();
        let project = fs::canonicalize(project).unwrap();
        let stderr = root.join(format!("stderr-{}", self.runs));
        let base = |program: &std::path::Path| {
            let mut command = Command::new(program);
            command
                .env_clear()
                .env("HOME", &self.daemon.home)
                .env("XDG_CONFIG_HOME", self.daemon.home.join(".config"))
                .env("PATH", &self.daemon.path)
                .env(arc_core::ARC_SOCKET_PATH, &self.daemon.fixture.socket)
                .env(arc_core::ARC_DB_PATH, &self.daemon.fixture.database)
                .env("LOAD_FIXTURE", env!("CARGO_BIN_EXE_arc-load-fixture"))
                .env("LOAD_STARTS", &self.starts)
                .env("LOAD_RSS", (4 * MIB).to_string())
                .env("LOAD_CPU", "1")
                .env(
                    "LOAD_READY",
                    if spec.hold {
                        ready.as_os_str()
                    } else {
                        "".as_ref()
                    },
                )
                .env(
                    "LOAD_RELEASE",
                    if spec.hold {
                        release.as_os_str()
                    } else {
                        "".as_ref()
                    },
                )
                .current_dir(&project)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(fs::File::create(&stderr).unwrap());
            instrumentation::forward(&mut command);
            command
        };
        let mut args: Vec<String> = match spec.vendor {
            Some(vendor) => vec!["hook-exec".into(), "--arc-vendor".into(), vendor.into()],
            None => vec!["exec".into()],
        };
        args.extend(["--".into(), spec.program.into(), spec.verb.into()]);
        let session = Session::spawn(
            std::path::Path::new(env!("CARGO_BIN_EXE_arcctl")),
            &args,
            base,
            spec.terminal,
            &root.join(format!("pid-{}", self.runs)),
        );
        // The newest job, once one newer than this rig's last is recorded.
        let last = self.last_job;
        let newest = eventually(
            "the job is recorded",
            || {
                self.rows("SELECT rowid AS seq,id FROM jobs ORDER BY rowid DESC LIMIT 1")
                    .pop()
                    .unwrap_or(Value::Null)
            },
            |row| row["seq"].as_u64().is_some_and(|seq| seq > last),
        );
        self.last_job = newest["seq"].as_u64().unwrap();
        Run {
            session,
            job: newest["id"].as_str().unwrap().to_owned(),
            ready,
            release,
        }
    }

    /// The recorded terminal signal of `job` (`foreground`, `background`,
    /// `unknown`).
    pub fn signal(&self, job: &str) -> String {
        let payload = self.scalar(&format!(
            "SELECT payload_redacted_json FROM audit_events
             WHERE id='traffic-scheduling-{job}' AND event_type='traffic.scheduling.v1'"
        ));
        serde_json::from_str(payload.as_str().unwrap_or("null")).unwrap_or_default()
    }

    pub fn entry_state(&self, job: &str) -> Value {
        self.scalar(&format!(
            "SELECT state FROM traffic_entries WHERE job_id='{job}'"
        ))
    }

    /// Wait until `job` is QUEUED with a recorded wait decision.
    pub fn wait_queued(&self, job: &str) {
        eventually(
            &format!("{job} queued with a wait decision"),
            || {
                self.scalar(&format!(
                    "SELECT (SELECT state FROM traffic_entries WHERE job_id='{job}')
                     || '/' || (SELECT count(*) FROM policy_decisions
                                WHERE job_id='{job}' AND decision='wait')"
                ))
            },
            |row| {
                row.as_str()
                    .and_then(|row| row.strip_prefix("QUEUED/"))
                    .is_some_and(|waits| waits != "0")
            },
        );
    }

    /// The permit `{memory, cpu, state, reserved_at}` of `job` (`Null` when none).
    pub fn permit(&self, job: &str) -> Value {
        self.rows(&format!(
            "SELECT memory_bytes_est AS memory,cpu_millis_est AS cpu,state,reserved_at
                 FROM permits WHERE job_id='{job}'"
        ))
        .pop()
        .unwrap_or(Value::Null)
    }

    pub fn wait_permit(&self, job: &str) -> Value {
        eventually(
            &format!("a permit for {job}"),
            || self.permit(job),
            Value::is_object,
        )
    }

    /// `[decision, reason_code, evidence]` of every recorded decision of `job`.
    pub fn decisions(&self, job: &str) -> Vec<(String, String, Value)> {
        self.rows(&format!(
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

    /// Admit reasons recorded for `job`, in order.
    pub fn admits(&self, job: &str) -> Vec<String> {
        self.decisions(job)
            .into_iter()
            .filter(|(kind, _, _)| kind == "admit")
            .map(|(_, reason, _)| reason)
            .collect()
    }

    /// Wait for a decision `(kind, reason)` of `job`; returns its evidence.
    pub fn wait_decision(&self, job: &str, kind: &str, reason: &str) -> Value {
        let found = eventually(
            &format!("decision {kind}/{reason} of {job}"),
            || self.decisions(job),
            |all| all.iter().any(|(k, r, _)| k == kind && r == reason),
        );
        found
            .into_iter()
            .find(|(k, r, _)| k == kind && r == reason)
            .unwrap()
            .2
    }

    /// The highest sampled tree RSS of `job` so far.
    pub fn peak(&self, job: &str) -> Option<u64> {
        self.scalar(&format!(
            "SELECT json_extract(process_tree_json,'$.memory_peak_bytes.value')
             FROM job_meter_summaries WHERE job_id='{job}'"
        ))
        .as_u64()
    }

    /// Wait until the held `run`'s child started (its ready marker).
    pub fn wait_ready(&self, run: &Run) {
        eventually("the child is ready", || run.ready.exists(), |r| *r);
    }

    /// Wait until the held `run` is ready and its tree was sampled.
    pub fn wait_sampled(&self, run: &Run) {
        self.wait_ready(run);
        eventually(
            "the job's tree RSS is sampled",
            || self.peak(&run.job),
            Option::is_some,
        );
    }

    /// Process-tree samples stored for `job` so far.
    pub fn samples(&self, job: &str) -> Option<u64> {
        self.scalar(&format!(
            "SELECT json_extract(process_tree_json,'$.samples')
             FROM job_meter_summaries WHERE job_id='{job}'"
        ))
        .as_u64()
    }

    /// Wait for one more sample of the running `run` than is stored now.
    pub fn wait_sampled_again(&self, run: &Run) {
        let seen = self.samples(&run.job).expect("sampled before");
        eventually(
            "a later sample of the running job",
            || self.samples(&run.job),
            |now| now.is_some_and(|now| now > seen),
        );
    }

    /// Wait until the job's terminal process tree is stored.
    pub fn wait_terminal(&self, job: &str) {
        eventually(
            &format!("the terminal tree of {job}"),
            || {
                self.scalar(&format!(
                    "SELECT json_extract(process_tree_json,'$.terminal') FROM job_meter_summaries WHERE job_id='{job}'"
                ))
            },
            |terminal| terminal.as_i64() == Some(1),
        );
    }

    /// One held job, released once sampled; returns its id after its
    /// terminal tree is stored.
    pub fn run_sampled(&mut self, spec: Spawn<'_>) -> String {
        let run = self.spawn(spec);
        self.wait_sampled(&run);
        run.release();
        let job = run.finish();
        self.wait_terminal(&job);
        job
    }

    /// `{reason, evidence}` of every learned `policy.changed` audit row.
    pub fn audits(&self) -> Vec<Value> {
        self.rows(
            "SELECT payload_redacted_json AS payload FROM audit_events
                 WHERE event_type='POLICY_LEARNED_CHANGED' ORDER BY rowid",
        )
        .into_iter()
        .map(|row| serde_json::from_str(row["payload"].as_str().unwrap()).unwrap())
        .collect()
    }

    /// The learned headroom audit rows (raised, lowered, foreground fallback).
    pub fn headroom_audits(&self) -> Vec<Value> {
        self.audits()
            .into_iter()
            .filter(|row| row["evidence"].get("headroom_after_permille").is_some())
            .collect()
    }

    /// The stored learned foreground state (`Null` before any observation).
    pub fn foreground(&self) -> Value {
        self.rows("SELECT * FROM policy_foreground_state WHERE scope='host'")
            .pop()
            .unwrap_or(Value::Null)
    }

    pub fn job_state(&self, job: &str) -> String {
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
        let deadline = Instant::now() + Duration::from_secs(60);
        let status = loop {
            if let Some(status) = self.session.child.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "watchdog: arcctl for {} did not exit within 60 s",
                self.job
            );
            std::thread::sleep(Duration::from_millis(2));
        };
        let mut stdout = String::new();
        if let Some(mut pipe) = self.session.child.stdout.take() {
            pipe.read_to_string(&mut stdout).unwrap();
        }
        assert!(status.success(), "{} exited {status:?}", self.job);
        assert_eq!(stdout.trim(), "done", "{}", self.job);
        self.job.clone()
    }
}

impl Rig {
    /// Wait until the learned foreground state, updated after its last
    /// step, recorded `pressure` from a later running sample.
    pub fn wait_sample_after_step(&self, pressure: &str) -> Value {
        eventually(
            &format!("a {pressure} sample folded after the last headroom step"),
            || self.foreground(),
            |state| {
                state["pressure"] == pressure
                    && match (
                        state["updated_at_ms"].as_u64(),
                        state["last_step_at_ms"].as_u64(),
                    ) {
                        (Some(updated), Some(step)) => updated > step,
                        _ => false,
                    }
            },
        )
    }
}
