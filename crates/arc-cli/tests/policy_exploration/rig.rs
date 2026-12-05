//! Lane B (task-2b) rig: the injected-sample daemon
//! (`arc-pressure-daemon-fixture`: only memory pressure and swap are
//! injected), built `arcctl exec -- gradle test` of an offline stub, the
//! explicit tuning file and direct reads of the recorded rows. It restarts
//! on the same database with a new tuning file (POL-014 host profiles).
//!
//! The stub waits for a write to its `go/<pid>` FIFO (the exit code), so
//! every outcome is chosen by the test after it observed the recorded
//! state, never by elapsed time. Stubs exit at once when the rig writes
//! `abort` (drop on every exit path); every `arcctl` child is killed and
//! reaped on drop; the daemon stops and the fixture directory is removed
//! when the rig drops.
use crate::child_watchdog;
use crate::policy_daemon::{eventually, Mode, PolicyDaemon};
use crate::rows::Rows;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    process::{Child, ExitStatus, Stdio},
};

/// The Test signature of `gradle test` run from the fixture HOME.
pub const TEST: &str = "TEST|GRADLE|";
/// The Build signature of `gradle build` (L0 bound 2 at 4000 millicores).
pub const BUILD: &str = "BUILD|GRADLE|";
/// The Lint signature of `gradle detekt` (L0 bound 4 at 4000 millicores).
pub const LINT: &str = "LINT|GRADLE|";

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

pub struct Launch {
    child: Option<Child>,
    pub observer: u32,
}

impl Launch {
    pub fn wait(mut self) -> ExitStatus {
        let mut child = self.child.take().unwrap();
        child_watchdog::wait_child(&mut child, "arcctl exec gradle test").unwrap()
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
    rows: RefCell<Option<Rows>>,
    daemon: Option<PolicyDaemon>,
}

impl Rig {
    /// The pressure fixture with `tuning`, the 1 s active Meter cadence and
    /// an explicit Traffic CPU budget (millicores).
    pub fn start(tuning: Value, cpu_budget: &str) -> Self {
        let daemon = PolicyDaemon::prepare(Mode::Pressure)
            .with_tuning(&tuning)
            .with_env("ARC_METER_ACTIVE_1S", "1")
            .with_env("ARC_TRAFFIC_CPU_BUDGET_MILLIS", cpu_budget);
        fs::create_dir_all(daemon.fixture.root.join("go")).unwrap();
        let root = daemon.fixture.root.display().to_string();
        daemon.stub("gradle", &STUB.replace("ROOT", &root));
        let daemon = daemon.start();
        let rows = Rows::open(&daemon);
        Self {
            rows: RefCell::new(Some(rows)),
            daemon: Some(daemon),
        }
    }

    pub fn daemon(&self) -> &PolicyDaemon {
        self.daemon.as_ref().unwrap()
    }

    /// Stop the daemon, replace the tuning file and start it again on the
    /// same database (the configuration is read once at startup).
    pub fn restart(&mut self, tuning: Value) {
        self.rows.borrow_mut().take();
        let mut daemon = self.daemon.take().unwrap();
        daemon.stop();
        let _ = fs::remove_file(daemon.fixture.root.join("runtime.json"));
        fs::write(daemon.fixture.root.join("tuning.json"), tuning.to_string()).unwrap();
        let daemon = daemon.start();
        *self.rows.borrow_mut() = Some(Rows::open(&daemon));
        self.daemon = Some(daemon);
    }

    pub fn rows(&self, sql: &str) -> Vec<Value> {
        self.rows.borrow_mut().as_mut().unwrap().read(sql)
    }

    pub fn launch(&self) -> Launch {
        self.launch_task("test")
    }

    /// `arcctl exec -- gradle <task>`.
    pub fn launch_task(&self, task: &str) -> Launch {
        let mut process = self
            .daemon()
            .arcctl_command(&["exec", "--", "gradle", task]);
        process.stdout(Stdio::null()).stderr(Stdio::null());
        let child = process.spawn().unwrap();
        Launch {
            observer: child.id(),
            child: Some(child),
        }
    }

    pub fn jobs(&self) -> Vec<Value> {
        self.rows(
            "SELECT j.id AS id,j.state AS state,l.observer_pid AS observer,l.child_pid AS pid,
               o.samples AS samples,s.process_tree_json IS NOT NULL AS tree,
               EXISTS(SELECT 1 FROM permits p WHERE p.job_id=j.id AND p.state='ACTIVE') AS permit,
               coalesce(json_extract(s.process_tree_json,'$.terminal'),0) AS finalized
             FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id
             LEFT JOIN policy_job_observations o ON o.job_id=j.id
             LEFT JOIN job_meter_summaries s ON s.job_id=j.id
             ORDER BY j.created_at,j.id",
        )
    }

    pub fn until(&self, launch: &Launch, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        eventually(
            what,
            || {
                self.jobs()
                    .into_iter()
                    .find(|job| job["observer"] == launch.observer)
                    .unwrap_or(Value::Null)
            },
            |job| !job.is_null() && done(job),
        )
    }

    /// The job once it holds a permit and its child runs.
    pub fn running(&self, launch: &Launch) -> Value {
        self.until(launch, "a RUNNING job holding a permit", |j| {
            j["state"] == "RUNNING" && j["permit"] == 1 && j["pid"].is_u64()
        })
    }

    /// The job once a running Meter sample was committed (with it, while
    /// adaptive learning is active, its observation in the same savepoint).
    pub fn sampled(&self, launch: &Launch) -> Value {
        self.until(launch, "a sampled RUNNING job", |j| {
            j["state"] == "RUNNING" && j["tree"] == 1 && j["pid"].is_u64()
        })
    }

    /// Let an observed RUNNING job's stub exit with `code`.
    pub fn release(&self, job: &Value, code: u8) {
        let pid = job["pid"].as_u64().unwrap();
        let path = self.daemon().fixture.root.join("go").join(pid.to_string());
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
        writeln!(writer, "{code}").unwrap();
    }

    /// Run one job to completion with `code`: admitted, released, exited.
    pub fn finish(&self, launch: Launch, code: u8) -> Value {
        let job = self.running(&launch);
        self.release(&job, code);
        assert_eq!(launch.wait().code(), Some(i32::from(code)));
        job
    }

    /// Run one job that a Meter sample observed, then wait for its terminal
    /// tree report (and with it the completion hooks).
    pub fn train(&self, code: u8) -> Value {
        self.train_task("test", code)
    }

    /// [`Self::train`] for `gradle <task>`.
    pub fn train_task(&self, task: &str, code: u8) -> Value {
        let launch = self.launch_task(task);
        let job = self.sampled(&launch);
        self.release(&job, code);
        assert_eq!(launch.wait().code(), Some(i32::from(code)));
        self.finalized(&job["id"]);
        job
    }

    /// [`Self::train`] for runs of different signatures in one Meter
    /// cycle: all are admitted and sampled together, then each is released
    /// with its code and completed in the given order.
    pub fn train_together(&self, runs: &[(&str, u8)]) -> Vec<Value> {
        let launches: Vec<Launch> = runs
            .iter()
            .map(|(task, _)| self.launch_task(task))
            .collect();
        let jobs: Vec<Value> = launches.iter().map(|l| self.sampled(l)).collect();
        for ((launch, job), (_, code)) in launches.into_iter().zip(&jobs).zip(runs) {
            self.release(job, *code);
            assert_eq!(launch.wait().code(), Some(i32::from(*code)));
            self.finalized(&job["id"]);
        }
        jobs
    }

    /// After a job exited: wait until it is terminal, then, only when a
    /// running sample recorded its observation, until its completion hooks
    /// ran. A job with no observation has nothing left for them to change.
    pub fn settled(&self, id: &Value) {
        eventually(
            "a terminal job",
            || self.jobs(),
            |jobs| {
                jobs.iter()
                    .any(|j| &j["id"] == id && j["state"] != "RUNNING" && j["permit"] == 0)
            },
        );
        let observed = self.rows(&format!(
            "SELECT 1 AS observed FROM policy_job_observations WHERE job_id='{}'",
            id.as_str().unwrap()
        ));
        if !observed.is_empty() {
            self.finalized(id);
        }
    }

    pub fn finalized(&self, id: &Value) {
        eventually(
            "the terminal tree report",
            || self.jobs(),
            |jobs| jobs.iter().any(|j| &j["id"] == id && j["finalized"] == 1),
        );
    }

    /// Recorded decisions of one job: `[kind, reason, evidence]`.
    pub fn decisions(&self, id: &Value) -> Vec<Value> {
        self.rows(&format!(
            "SELECT decision,reason_code AS reason,learned_evidence_json AS evidence
             FROM policy_decisions WHERE job_id='{}' ORDER BY rowid",
            id.as_str().unwrap()
        ))
        .into_iter()
        .map(|row| {
            let evidence = row["evidence"]
                .as_str()
                .map_or(Value::Null, |e| serde_json::from_str(e).unwrap());
            json!([row["decision"], row["reason"], evidence])
        })
        .collect()
    }

    /// Wait until the job has a decision `kind` with `reason`.
    pub fn decided(&self, id: &Value, kind: &str, reason: &str) -> Value {
        eventually(
            &format!("a recorded {kind}/{reason} decision"),
            || self.decisions(id),
            |rows| rows.iter().any(|d| d[0] == kind && d[1] == reason),
        )
        .into_iter()
        .find(|d| d[0] == kind && d[1] == reason)
        .unwrap()
    }

    /// The `policy.changed` payloads of learned changes with `reason`.
    pub fn audits(&self, reason: &str) -> Vec<Value> {
        self.rows(
            "SELECT payload_redacted_json AS payload FROM audit_events
             WHERE event_type='policy.changed' AND entity_id='policy.learning' ORDER BY rowid",
        )
        .into_iter()
        .map(|row| serde_json::from_str::<Value>(row["payload"].as_str().unwrap()).unwrap())
        .filter(|p| p["reason"] == reason)
        .collect()
    }

    pub fn explorations(&self) -> Vec<Value> {
        self.rows(
            "SELECT job_id,signature_key AS signature,base_window AS base,
               chosen_window AS chosen,l0_bound,seed_state,budget_before,budget_after,outcome,
               refused_reason,pressure,policy_version,sample_count,
               confidence_permille AS confidence,decided_at_ms AS decided_at
             FROM policy_explorations ORDER BY id",
        )
    }

    pub fn versions(&self) -> Vec<Value> {
        self.rows(
            "SELECT id,parent_id,active,rolled_back_from,policy_version,
               json_extract(learned_state_json,'$.window_size') AS window,
               host_logical_cores AS cores,host_memory_bytes AS memory
             FROM policy_versions ORDER BY id",
        )
    }

    /// The stored window row of the Test signature.
    pub fn window(&self) -> Value {
        self.window_of(TEST)
    }

    /// The stored window row of the signature starting with `prefix`.
    pub fn window_of(&self, prefix: &str) -> Value {
        self.rows(&format!(
            "SELECT window_size AS window,l0_bound,version,previous_window,last_reason,
               fallback_reason,host_logical_cores AS cores,host_memory_bytes AS memory
             FROM policy_adaptive_windows WHERE substr(signature_key,1,{})='{prefix}'",
            prefix.len()
        ))
        .pop()
        .unwrap_or(Value::Null)
    }

    pub fn switch(&self, key: &str, value: &str) {
        let set = self.daemon().arcctl(&["switch", "set", key, value]);
        assert!(set.status.success(), "{set:?}");
    }

    /// Inject a memory pressure level and wait until the Meter published it.
    pub fn pressure(&self, level: &str) {
        self.daemon().set_pressure(level);
        let wanted = level.to_ascii_lowercase();
        eventually(
            "the injected pressure published by Meter",
            || {
                let snapshot = self.daemon().json(&["meter", "snapshot"]);
                snapshot["host"]["memory_pressure"]["reading"]["value"].clone()
            },
            |value| {
                value
                    .as_str()
                    .is_some_and(|v| v.eq_ignore_ascii_case(&wanted))
            },
        );
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(daemon) = &self.daemon {
            let _ = fs::write(daemon.fixture.root.join("abort"), b"");
        }
        self.rows.borrow_mut().take();
    }
}

/// The SplitMix64 reference the daemon's choices are checked against.
pub fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
