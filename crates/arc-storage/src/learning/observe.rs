//! The job-completion and running-sample hooks (Phase 4 contract, wave 1).
//!
//! Both run on the daemon's single writer inside the transaction that
//! stores the existing job Meter reading (`db_worker::resource_samples`),
//! within a savepoint: a hook error rolls back the hook's own writes only
//! and never loses the Meter reading. Neither hook signals or stops a job.
//!
//! - [`completion`]: each time a terminal process-tree report is stored
//!   (first without, later possibly with the waited CPU; implementations are
//!   idempotent per job). While `learning.enabled` is OFF, record a private
//!   exclusion receipt (AT-POL-03). Lane A folds eligible readings into its
//!   cost and prediction-error statistics. Lane B records window outcomes
//!   while `traffic.adaptive` is also ON.
//! - [`running`]: after each committed process-tree sample of a RUNNING job,
//!   with the host swap and memory pressure of that Meter publication. Lane
//!   A's TRF-016 reservation raise runs whatever the gate (a measurement,
//!   not a learned value); Lane B records overlap and swap only while
//!   adaptive is active.
//! - Phase 4 learning-and-foreground (wave-1 identity hooks): on completion,
//!   Lane A's `foreground`, Lane B's `rebuild_cost` and `versions`; on a
//!   running sample, Lane A's `foreground`. All only while
//!   `learning.enabled` is ON. Lane B stamps this host's profile on the
//!   signature's statistics after each fold (POL-014); its versions are
//!   recorded at each learned window step and its rebuild costs at ranking
//!   time, where the producing job is joined (births arrive after exit).
//! - Switch catalogue Lane B (`meter.enabled`, SRS 15.5 L2127): while the
//!   committed switch is OFF ([`measuring`] is false) neither hook records
//!   anything; the Meter writers that call them record nothing either.
use crate::jobs::JobResult;
use arc_core::meter::MemoryPressure;
use arc_ipc::{
    jobs::{JobId, JobSnapshot},
    meter::job_tree::ProcessTreeReport,
};
use arc_policy::learning::{LearningGate, PolicyTuning, WorkloadSignature};
use rusqlite::Connection;

/// The host reading of the Meter publication a sample was taken after.
/// The memory pressure and swap may come from the injected test source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HostSample {
    pub swap_used_bytes: Option<u64>,
    pub memory_pressure: Option<MemoryPressure>,
}

pub struct Completion<'a> {
    pub job: &'a JobSnapshot,
    pub signature: &'a WorkloadSignature,
    pub report: &'a ProcessTreeReport,
    pub gate: LearningGate,
    pub tuning: &'a PolicyTuning,
    pub now_ms: u64,
}

pub struct RunningSample<'a> {
    pub job: &'a JobSnapshot,
    pub signature: &'a WorkloadSignature,
    /// RSS of the job's process tree in this sample, bytes.
    pub tree_rss_bytes: Option<u64>,
    /// Largest tree RSS sampled so far, bytes.
    pub peak_rss_bytes: Option<u64>,
    pub host: HostSample,
    pub gate: LearningGate,
    pub tuning: &'a PolicyTuning,
    pub now_ms: u64,
}

/// Whether usage measurement is recording: the committed `meter.enabled`
/// (default ON). Every Meter writer (job process-tree samples and their
/// terminal reports, job Meter reports, usage rollups and these learning
/// hooks) reads it in its own transaction and records nothing while it is
/// OFF, keeping the data already recorded. Host pressure sampling for
/// admission is in memory and never reads it.
pub fn measuring(connection: &Connection) -> JobResult<bool> {
    Ok(super::state(
        connection,
        arc_ipc::governor::GovernorSwitchKey::MeterEnabled,
    )?
    .enabled)
}

pub(crate) fn isolated(
    connection: &Connection,
    apply: impl FnOnce() -> JobResult<()>,
) -> JobResult<()> {
    connection.execute_batch("SAVEPOINT arc_learning_hook")?;
    match apply() {
        Ok(()) => connection.execute_batch("RELEASE arc_learning_hook")?,
        Err(_) => {
            connection.execute_batch("ROLLBACK TO arc_learning_hook; RELEASE arc_learning_hook")?
        }
    }
    Ok(())
}

fn job_and_signature(
    connection: &Connection,
    job_id: &str,
) -> JobResult<Option<(JobSnapshot, WorkloadSignature)>> {
    let Ok(id) = JobId::try_from(job_id.to_owned()) else {
        return Ok(None);
    };
    let Some(job) = crate::jobs::get(connection, &id)? else {
        return Ok(None);
    };
    Ok(super::signature(connection, &job)?.map(|signature| (job, signature)))
}

/// A terminal process-tree report was stored for `job_id`.
pub fn completion(
    connection: &Connection,
    job_id: &str,
    report: &ProcessTreeReport,
    now_ms: u64,
) -> JobResult<()> {
    isolated(connection, || {
        if !measuring(connection)? {
            return Ok(());
        }
        let gate = super::gate(connection)?;
        if !gate.learning_active() {
            return crate::learning_stats::record_terminal_disabled(connection, job_id, now_ms);
        }
        let Some((job, signature)) = job_and_signature(connection, job_id)? else {
            return Ok(());
        };
        let tuning = super::tuning();
        let completion = Completion {
            job: &job,
            signature: &signature,
            report,
            gate,
            tuning: &tuning,
            now_ms,
        };
        crate::learning_stats::on_completion(connection, &completion)?;
        // POL-014: the statistics now include a sample on this host.
        super::host_profile::stamp_statistics(connection, &signature.key())?;
        if gate.adaptive_active() {
            crate::adaptive_windows::on_completion(connection, &completion)?;
            // NFR-028: the window row names the power hold its growth waits on.
            let hold = super::power::current().primary();
            super::power::stamp_window(connection, &signature.key(), hold)?;
        }
        // Phase 4 learning-and-foreground hooks (wave-1 identity).
        super::foreground::on_completion(connection, &completion)?;
        super::rebuild_cost::on_completion(connection, &completion)?;
        super::versions::on_completion(connection, &completion)?;
        Ok(())
    })
}

/// One committed process-tree sample of the RUNNING job `job_id`.
pub fn running(
    connection: &Connection,
    job_id: &str,
    tree_rss_bytes: Option<u64>,
    peak_rss_bytes: Option<u64>,
    host: HostSample,
    now_ms: u64,
) -> JobResult<()> {
    isolated(connection, || {
        if !measuring(connection)? {
            return Ok(());
        }
        let Some((job, signature)) = job_and_signature(connection, job_id)? else {
            return Ok(());
        };
        let gate = super::gate(connection)?;
        let tuning = super::tuning();
        let sample = RunningSample {
            job: &job,
            signature: &signature,
            tree_rss_bytes,
            peak_rss_bytes,
            host,
            gate,
            tuning: &tuning,
            now_ms,
        };
        crate::learning_stats::on_running_sample(connection, &sample)?;
        if gate.adaptive_active() {
            crate::adaptive_windows::on_running_sample(connection, &sample)?;
        }
        // Lane A (POL-008); frozen while `learning.enabled` is OFF.
        if gate.learning_active() {
            super::foreground::on_running_sample(connection, &sample)?;
        }
        Ok(())
    })
}
