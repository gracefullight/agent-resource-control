//! Lane C rig: the injected-sample daemon (`arc-pressure-daemon-fixture`)
//! whose power sample comes only from `ARC_POWER_CONTROL` (file `power`),
//! the explicit tuning file, built `arcctl exec -- gradle test` of an
//! offline stub, and direct read-only reads of the recorded rows.
//!
//! The stub waits for a write to its `go/<pid>` FIFO (the exit code), so
//! every outcome is chosen after the test observed the recorded state,
//! never by elapsed time. Stubs exit at once when the rig writes `abort`
//! (drop on every exit path); every `arcctl` child is killed and reaped on
//! drop; the daemon stops and the fixture directory is removed with the
//! `PolicyDaemon`.
use crate::child_watchdog;
use crate::policy_daemon::{eventually, Mode, PolicyDaemon};
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    process::{Child, Stdio},
};

/// The Test signature of `gradle test` run from the fixture HOME.
pub const TEST: &str = "TEST|GRADLE|";

const STUB: &str = r#"#!/bin/bash
root='ROOT'
gate="$root/go/$$"
mkfifo "$gate" || exit 3
exec 3<>"$gate" || exit 3
alive() { [[ -d "$root" && ! -e "$root/abort" ]]; }
while ! read -r -t 1 code <&3; do
  alive || exit 3
done
exit "$code"
"#;

/// One sample gives confidence 1.0 and one clean run is a full streak, so
/// every growth and exploration below is decided by the power sample alone.
pub fn tuning() -> Value {
    json!({"min_samples": 1, "confidence_threshold": 0.5, "hysteresis_count": 1,
           "adaptive_interval_ms": 0, "regression_window_jobs": 1,
           "exploration_budget": 2, "exploration_seed": 66,
           "exploration_confidence_threshold": 0.5})
}

pub struct Launch {
    child: Option<Child>,
    pub observer: u32,
}

impl Launch {
    fn wait(mut self) -> Option<i32> {
        let mut child = self.child.take().unwrap();
        child_watchdog::wait_child(&mut child, "arcctl exec gradle test")
            .unwrap()
            .code()
    }
}

impl Drop for Launch {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub struct Rig {
    pub daemon: PolicyDaemon,
}

impl Rig {
    /// The pressure fixture with [`tuning`] and the injected power sample
    /// `power` (see `memory_pressure_daemon.rs`).
    pub fn start(power: &str) -> Self {
        let daemon = PolicyDaemon::prepare(Mode::Pressure)
            .with_tuning(&tuning())
            .with_env("ARC_METER_ACTIVE_1S", "1")
            .with_env("ARC_TRAFFIC_CPU_BUDGET_MILLIS", "4000");
        let control = daemon.fixture.root.join("power");
        let daemon = daemon.with_env("ARC_POWER_CONTROL", &control);
        fs::create_dir_all(daemon.fixture.root.join("go")).unwrap();
        let root = daemon.fixture.root.display().to_string();
        daemon.stub("gradle", &STUB.replace("ROOT", &root));
        write_power(&daemon, power);
        let rig = Self {
            daemon: daemon.start(),
        };
        rig.power_published(power);
        rig
    }

    /// Inject a power sample and wait until the Meter published it.
    pub fn power(&self, power: &str) {
        write_power(&self.daemon, power);
        self.power_published(power);
    }

    fn power_published(&self, power: &str) -> Value {
        let words: Vec<&str> = power.split_whitespace().collect();
        eventually(
            "the injected power sample published by Meter",
            || self.daemon.json(&["meter", "power"]),
            |state| {
                state["source"] == words[0]
                    && state["low_power_mode"] == words[2]
                    && state["thermal_pressure"] == words[3]
            },
        )
    }

    pub fn rows(&self, sql: &str) -> Vec<Value> {
        self.daemon.rows(sql)
    }

    pub fn launch(&self) -> Launch {
        let mut process = self
            .daemon
            .arcctl_command(&["exec", "--", "gradle", "test"]);
        process.stdout(Stdio::null()).stderr(Stdio::null());
        let child = process.spawn().unwrap();
        Launch {
            observer: child.id(),
            child: Some(child),
        }
    }

    fn job(&self, launch: &Launch, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        eventually(
            what,
            || {
                self.rows(&format!(
                    "SELECT j.id AS id,j.state AS state,l.child_pid AS pid,
                       s.process_tree_json IS NOT NULL AS tree,
                       coalesce(json_extract(s.process_tree_json,'$.terminal'),0) AS finalized
                     FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id
                     LEFT JOIN job_meter_summaries s ON s.job_id=j.id
                     WHERE l.observer_pid={}",
                    launch.observer
                ))
                .pop()
                .unwrap_or(Value::Null)
            },
            |job| !job.is_null() && done(job),
        )
    }

    /// The job once a running Meter sample was committed (with it, while
    /// adaptive learning is active, its observation).
    pub fn sampled(&self, launch: &Launch) -> Value {
        self.job(launch, "a sampled RUNNING job", |j| {
            j["state"] == "RUNNING" && j["tree"] == 1 && j["pid"].is_u64()
        })
    }

    /// Let the sampled job's stub exit 0, then wait for its terminal tree
    /// report (and with it the completion hooks).
    pub fn complete(&self, launch: Launch, job: &Value) {
        let pid = job["pid"].as_u64().unwrap();
        let path = self.daemon.fixture.root.join("go").join(pid.to_string());
        let mut writer = eventually(
            "the running stub's release FIFO",
            || match OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
                .open(&path)
            {
                Ok(file) => Some(file),
                Err(e)
                    if e.kind() == io::ErrorKind::NotFound
                        || e.raw_os_error() == Some(libc::ENXIO) =>
                {
                    None
                }
                Err(e) => panic!("{}: {e}", path.display()),
            },
            Option::is_some,
        )
        .unwrap();
        writeln!(writer, "0").unwrap();
        let observer = launch.observer;
        assert_eq!(launch.wait(), Some(0));
        let done = Launch {
            child: None,
            observer,
        };
        self.job(&done, "the terminal tree report", |j| j["finalized"] == 1);
    }

    /// Run one clean job to completion; its row.
    pub fn train(&self) -> Value {
        let launch = self.launch();
        let job = self.sampled(&launch);
        self.complete(launch, &job);
        job
    }

    /// Recorded decisions of one job: `{decision, reason, power_reason}`.
    pub fn decisions(&self, job: &Value) -> Vec<Value> {
        self.rows(&format!(
            "SELECT decision,reason_code AS reason,power_reason FROM policy_decisions
             WHERE job_id='{}' ORDER BY rowid",
            job["id"].as_str().unwrap()
        ))
    }

    /// The exploration row of one job, if any.
    pub fn exploration(&self, job: &Value) -> Option<Value> {
        self.rows(&format!(
            "SELECT outcome,refused_reason,base_window AS base,chosen_window AS chosen,
               budget_before,budget_after FROM policy_explorations WHERE job_id='{}'",
            job["id"].as_str().unwrap()
        ))
        .pop()
    }

    /// The stored window row of the Test signature.
    pub fn window(&self) -> Value {
        self.rows(&format!(
            "SELECT window_size AS window,last_reason,power_reason
             FROM policy_adaptive_windows WHERE substr(signature_key,1,{})='{TEST}'",
            TEST.len()
        ))
        .pop()
        .unwrap_or(Value::Null)
    }

    pub fn switch(&self, key: &str, value: &str) {
        let set = self.daemon.arcctl(&["switch", "set", key, value]);
        assert!(set.status.success(), "{set:?}");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::write(self.daemon.fixture.root.join("abort"), b"");
    }
}

/// Replace the control file atomically, so the sampler never reads a torn
/// sample.
fn write_power(daemon: &PolicyDaemon, power: &str) {
    let staged = daemon.fixture.root.join("power.staged");
    fs::write(&staged, power).unwrap();
    fs::rename(staged, daemon.fixture.root.join("power")).unwrap();
}
