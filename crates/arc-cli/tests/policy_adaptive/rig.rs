//! Lane B rig: the injected-sample daemon (`arc-pressure-daemon-fixture`:
//! only memory pressure and swap are injected), built `arcctl exec` of the
//! offline stub toolchain, and direct reads of the recorded rows.
//!
//! Each stub (`gradle`, `tsc`) waits for a write to its `go/<pid>` FIFO
//! (the exit code) after observing the job's recorded samples, so every
//! outcome is chosen from recorded state, never from elapsed time. Stubs exit
//! at once when the rig writes `abort` (drop on every exit path), and every
//! `arcctl` child is killed and reaped on drop.
use crate::child_watchdog;
use crate::diagnostics::Stderrs;
use crate::policy_daemon::{eventually, Mode, PolicyDaemon};
use crate::rows::Rows;
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::{Child, ExitStatus, Stdio},
};

pub const WINDOW_REASONS: [&str; 3] = ["window_grown", "window_shrunk", "fallback_l0"];

pub struct Launch {
    child: Option<Child>,
    pub observer: u32,
    label: String,
}

impl Launch {
    /// Wait (60 s diagnostic watchdog) for `arcctl exec` to exit.
    pub fn wait(mut self) -> ExitStatus {
        let mut child = self.child.take().unwrap();
        child_watchdog::wait_child(&mut child, &self.label).unwrap()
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
    rows: RefCell<Rows>,
    governor_revision: Cell<u64>,
    stderrs: Stderrs,
    pub daemon: PolicyDaemon,
}

impl Rig {
    /// The pressure fixture with the explicit tuning file, the 1 s active
    /// Meter cadence and an explicit Traffic CPU budget (millicores).
    pub fn start(tuning: Value, cpu_budget: &str) -> Self {
        // Nondeterminism cause: retention's first tick, 2 s after start, runs
        // the sweep cadence on a tokio blocking thread at macOS background
        // priority. On a saturated host that thread stays runnable without
        // CPU, and the daemon's exit after SIGTERM waits for it past the 60 s
        // stop watchdog. Nothing here exercises retention or the sweep, so
        // the documented seam moves the first tick an hour away.
        let daemon = PolicyDaemon::prepare(Mode::Pressure)
            .with_tuning(&tuning)
            .with_env("ARC_METER_ACTIVE_1S", "1")
            .with_env("ARC_RETENTION_INTERVAL_MS", "3600000")
            .with_env("ARC_TRAFFIC_CPU_BUDGET_MILLIS", cpu_budget);
        let root = daemon.fixture.root.display().to_string();
        fs::create_dir_all(daemon.fixture.root.join("go")).unwrap();
        let script = format!(
            r#"#!/bin/bash
root='{root}'
gate="$root/go/$$"
mkfifo "$gate" || exit 3
exec 3<>"$gate" || exit 3
alive() {{ [[ -d "$root" && ! -e "$root/abort" ]]; }}
while ! read -r -t 1 code work <&3; do
  alive || exit 3
done
while (( work > 0 )); do
  alive || exit 3
  chunk=$((work < 250 ? work : 250))
  printf -v pause '0.%03d' "$chunk"
  sleep "$pause"
  work=$((work - chunk))
done
exit "$code"
"#
        );
        daemon.stub("gradle", &script);
        daemon.stub("tsc", &script);
        let daemon = daemon.start();
        // Settle the first Meter pass before any arcctl (cause named there).
        let (fixture, fresh) = (&daemon.fixture, Default::default());
        crate::meter_settled::first_meter_pass(&fixture.socket, &fixture.database, &fresh);
        Self {
            rows: RefCell::new(Rows::open(&daemon)),
            governor_revision: Cell::new(0),
            stderrs: Stderrs::default(),
            daemon,
        }
    }

    pub fn rows(&self, sql: &str) -> Vec<Value> {
        self.rows.borrow_mut().read(sql)
    }

    /// `arcctl exec -- <command>` from the fixture HOME.
    pub fn launch(&self, command: &[&str]) -> Launch {
        self.launch_in(&self.daemon.home, command)
    }

    pub fn launch_in(&self, project: &Path, command: &[&str]) -> Launch {
        let mut args = vec!["exec", "--"];
        args.extend_from_slice(command);
        let mut process = self.daemon.arcctl_command(&args);
        process.current_dir(project);
        let (stderr, file) = self.stderrs.file(&self.daemon.fixture.root);
        process.stdout(Stdio::null()).stderr(file);
        let child = process.spawn().unwrap();
        let label = format!(
            "arcctl exec {} (observer {})",
            command.join(" "),
            child.id()
        );
        self.stderrs.name(stderr, label.clone());
        let observer = child.id();
        let launch = Launch {
            observer,
            child: Some(child),
            label,
        };
        // One preparation at a time (cause named in `prepared.rs`).
        crate::prepared::settle(self, observer, &launch.label, || {
            self.stderrs.noticed(stderr)
        });
        launch
    }

    /// Every recorded job with its lifecycle, Lane B observation and Meter
    /// tree state, oldest first.
    pub fn jobs(&self) -> Vec<Value> {
        self.rows(
            "SELECT j.id AS id,j.state AS state,j.job_class AS class,j.project_key,
               l.observer_pid AS observer,
               l.child_pid AS pid,o.samples AS samples,o.max_overlap AS overlap,
               o.max_pressure AS pressure,o.first_swap_used_bytes AS first_swap,
               o.max_swap_used_bytes AS swap,s.process_tree_json IS NOT NULL AS sampled,
               json_extract(s.process_tree_json,'$.samples') AS tree_samples,
               EXISTS(SELECT 1 FROM permits p WHERE p.job_id=j.id AND p.state='ACTIVE') AS active_permit,
               json_extract(s.report_json,'$.cpu_core_seconds.total') AS terminal_cpu,
               json_extract(s.process_tree_json,'$.waited_cpu_core_seconds.value') AS waited_cpu,
               json_extract(s.process_tree_json,'$.waited_cpu_core_seconds.basis') AS waited_basis,
               coalesce(json_extract(s.process_tree_json,'$.terminal'),0) AS finalized
             FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id
             LEFT JOIN policy_job_observations o ON o.job_id=j.id
             LEFT JOIN job_meter_summaries s ON s.job_id=j.id
             ORDER BY j.created_at,j.id",
        )
    }

    pub fn job(&self, launch: &Launch) -> Option<Value> {
        self.jobs()
            .into_iter()
            .find(|job| job["observer"] == launch.observer)
    }

    /// Snapshot the full adaptive state for a signature family across OFF jobs.
    pub fn adaptive_state(&self, prefix: &str) -> (Vec<Value>, Vec<Value>) {
        let rows = |table: &str, key: &str| {
            self.rows(&format!(
                "SELECT * FROM {table} WHERE substr(signature_key,1,{})='{prefix}' ORDER BY {key}",
                prefix.len()
            ))
        };
        (
            rows("policy_adaptive_windows", "signature_key"),
            rows("policy_job_observations", "job_id"),
        )
    }

    /// Poll the launch's job row until `done` holds.
    pub fn until(&self, launch: &Launch, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        eventually(
            what,
            || self.job(launch).unwrap_or(Value::Null),
            |job| !job.is_null() && done(job),
        )
    }

    /// Observe all members of an overlap in one read transaction.
    pub fn together<const N: usize>(
        &self,
        launches: [&Launch; N],
        what: &str,
        done: impl Fn(usize, &Value) -> bool,
    ) -> [Value; N] {
        eventually(
            what,
            || {
                let jobs = self.jobs();
                launches.map(|launch| {
                    jobs.iter()
                        .find(|job| job["observer"] == launch.observer)
                        .cloned()
                        .unwrap_or(Value::Null)
                })
            },
            |rows| {
                rows.iter()
                    .enumerate()
                    .all(|(index, row)| !row.is_null() && done(index, row))
            },
        )
    }

    /// Let the launch's stub exit with `code` once its job is RUNNING.
    pub fn release(&self, launch: &Launch, code: u8) -> Value {
        let job = self.until(launch, "a RUNNING job with a child", |job| {
            job["state"] == "RUNNING" && job["pid"].is_u64()
        });
        self.release_sample(&job, code, 0);
        job
    }

    /// Release an already observed RUNNING child by its fixture FIFO. An
    /// optional slow workload lets a stub supply a measured throughput loss.
    pub fn release_sample(&self, job: &Value, code: u8, extra_work_ms: u64) {
        assert_eq!(job["state"], "RUNNING", "{job}");
        let pid = job["pid"].as_u64().unwrap();
        let release = self.daemon.fixture.root.join("go").join(pid.to_string());
        let mut writer = eventually(
            "the running stub's release FIFO",
            || match OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
                .open(&release)
            {
                Ok(file) => Some(file),
                Err(error)
                    if error.kind() == io::ErrorKind::NotFound
                        || error.raw_os_error() == Some(libc::ENXIO) =>
                {
                    None
                }
                Err(error) => panic!("{}: {error}", release.display()),
            },
            Option::is_some,
        )
        .unwrap();
        writeln!(writer, "{code} {extra_work_ms}").unwrap();
    }

    /// Wait until the job's terminal tree report (and with it the Phase 4
    /// completion hook) is stored.
    pub fn finalized(&self, id: &Value) {
        self.finalized_all(&[id]);
    }

    pub fn finalized_all(&self, ids: &[&Value]) {
        eventually(
            "the terminal tree report",
            || self.jobs(),
            |jobs| {
                ids.iter().all(|id| {
                    jobs.iter()
                        .any(|job| &job["id"] == *id && job["finalized"] == 1)
                })
            },
        );
    }

    /// Wait for both terminal callbacks to settle while the switch is OFF.
    /// The terminal tree can precede the v1 report with waited CPU. The later
    /// tree write and its learning hook commit together.
    pub fn off_finalized(&self, ids: &[&Value]) {
        eventually(
            "terminal trees incorporating the recorded waited CPU while the switch is OFF",
            || self.jobs(),
            |jobs| {
                ids.iter().all(|id| {
                    jobs.iter().any(|job| {
                        &job["id"] == *id
                            && job["finalized"] == 1
                            && job["terminal_cpu"].is_number()
                            && job["waited_basis"] == "waited_rusage"
                            && job["terminal_cpu"] == job["waited_cpu"]
                    })
                })
            },
        );
    }

    /// Use the published Meter pair as the launch boundary for jobs whose
    /// first swap or maximum pressure cannot be corrected by a later sample.
    pub fn host_sample(&self, pressure: &str, swap: u64) {
        eventually(
            "the required pressure and swap published together by Meter",
            || {
                let mut snapshot = self.daemon.json(&["meter", "snapshot"]);
                let host = &mut snapshot["host"];
                (
                    host["memory_pressure"]["reading"]["value"].take(),
                    host["swap_used_bytes"]["reading"]["value"].take(),
                )
            },
            |(p, s)| *p == pressure && *s == swap,
        );
    }

    /// The stored window row of the signature starting with `prefix`.
    pub fn window(&self, prefix: &str) -> Option<Value> {
        self.rows(&format!(
            "SELECT signature_key AS signature,window_size AS window,l0_bound,version,
                   previous_window,pending_direction AS pending,pending_count,last_reason,
                   fallback_reason,recent_failure_rate,recent_swap_growth_bytes
                 FROM policy_adaptive_windows WHERE substr(signature_key,1,{})='{prefix}'",
            prefix.len()
        ))
        .pop()
    }

    /// The window of `prefix` in `arcctl policy windows --json`. The bound
    /// check reads the raw stored rows, not the read's clamped value.
    pub fn served(&self, prefix: &str) -> Option<Value> {
        for row in self.rows("SELECT window_size AS window,l0_bound FROM policy_adaptive_windows") {
            let (size, l0) = (row["window"].as_u64(), row["l0_bound"].as_u64());
            assert!(size >= Some(1) && size <= l0, "stored window {row}");
        }
        let read = self.daemon.json(&["policy", "windows"]);
        read["windows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["signature"].as_str().unwrap().starts_with(prefix))
            .cloned()
    }

    /// The `policy.changed` audit payloads of window changes of `prefix`.
    pub fn audits(&self, prefix: &str) -> Vec<Value> {
        self.rows(
            "SELECT payload_redacted_json AS payload FROM audit_events
                 WHERE event_type='policy.changed' AND entity_id='policy.learning' ORDER BY rowid",
        )
        .into_iter()
        .map(|row| serde_json::from_str::<Value>(row["payload"].as_str().unwrap()).unwrap())
        .filter(|p| {
            WINDOW_REASONS.contains(&p["reason"].as_str().unwrap_or(""))
                && p["evidence"]["signature"]
                    .as_str()
                    .is_some_and(|s| s.starts_with(prefix))
        })
        .collect()
    }

    /// The recorded decisions of one job: `[kind, reason, evidence]`.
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

    /// `arcctl daemon pause|resume --json` (the production Governor switch).
    pub fn governor(&self, action: &str) {
        let previous = self.governor_revision.get();
        let nonce = arc_core::process_identity::random_job_id().unwrap();
        let mutation = format!("{previous}-{nonce}");
        let output = self.daemon.arcctl(&[
            "daemon",
            action,
            "--json",
            "--expected-revision",
            &previous.to_string(),
            "--mutation-id",
            &mutation,
        ]);
        let mut reply = serde_json::from_slice::<Value>(&output.stdout)
            .unwrap_or_else(|error| panic!("Governor {action}: {error}: {output:?}"));
        // A lost immediate acknowledgement is recoverable only through the
        // receipt for that exact mutation and the current committed state.
        if reply["status"].is_null() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let acknowledged_mutation = stderr
                .lines()
                .find_map(|line| line.strip_prefix("Mutation: "))
                .unwrap_or_else(|| panic!("missing Governor {action} receipt: {output:?}"));
            assert_eq!(acknowledged_mutation, mutation);
            reply = eventually(
                "the committed Governor mutation receipt",
                || {
                    self.daemon
                        .json(&["daemon", "governor", "--mutation-id", &mutation])
                },
                |read| !read["mutation_result"].is_null(),
            );
            assert_eq!(reply["switch"], reply["mutation_result"]["switch"]);
            reply = reply["mutation_result"].take();
        } else {
            assert!(output.status.success(), "{output:?}");
        }
        assert_eq!(reply["status"], "COMMITTED", "{reply}");
        assert_eq!(reply["switch"]["enabled"], action == "resume", "{reply}");
        assert_eq!(reply["switch"]["revision"], previous + 1, "{reply}");
        self.governor_revision.set(previous + 1);
    }

    pub fn switch(&self, key: &str, value: &str) {
        let set = self.daemon.arcctl(&["switch", "set", key, value]);
        assert!(set.status.success(), "{set:?}");
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let fixture = &self.daemon.fixture;
        self.stderrs.report(&fixture.database, &fixture.root);
        let _ = fs::write(self.daemon.fixture.root.join("abort"), b"");
    }
}

/// Wait until the launch's job is waiting and its recorded wait matches.
pub fn waits(rig: &Rig, launch: &Launch, reason: &str) -> Value {
    let id = rig.until(launch, "a registered job", |_| true)["id"].clone();
    eventually(
        &format!("a recorded {reason} wait"),
        || rig.decisions(&id),
        |rows| rows.iter().any(|d| d[0] == "wait" && d[1] == reason),
    )
    .into_iter()
    .find(|d| d[0] == "wait" && d[1] == reason)
    .unwrap()
}

pub fn window_fields(rig: &Rig, prefix: &str) -> (Value, Value, Value, Value) {
    let w = rig.window(prefix).unwrap_or(Value::Null);
    (
        w["window"].clone(),
        w["version"].clone(),
        w["pending"].clone(),
        w["pending_count"].clone(),
    )
}

/// A RUNNING job whose process tree was sampled.
pub fn sampled(job: &Value) -> bool {
    job["state"] == "RUNNING" && job["sampled"] == 1
}

/// Each launch with its job row once sampled.
pub fn sampled_all(rig: &Rig, launches: Vec<Launch>) -> Vec<(Launch, Value)> {
    launches
        .into_iter()
        .map(|launch| {
            let job = rig.until(&launch, "a sampled job", sampled);
            (launch, job)
        })
        .collect()
}

pub fn finish(rig: &Rig, jobs: Vec<(Launch, Value)>, codes: &[u8]) -> Vec<Value> {
    assert_eq!(jobs.len(), codes.len());
    for ((_, job), code) in jobs.iter().zip(codes) {
        rig.release_sample(job, *code, 0);
    }
    jobs.into_iter()
        .zip(codes)
        .map(|((launch, job), code)| {
            assert_eq!(launch.wait().code(), Some(i32::from(*code)));
            job["id"].clone()
        })
        .collect()
}
