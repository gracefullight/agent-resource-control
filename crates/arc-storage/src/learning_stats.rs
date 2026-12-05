//! Lane A (task-2a): the L1 cost model's storage (POL-002, POL-006,
//! MET-028, TRF-016, AT-POL-02, AT-POL-03): `policy_learning_stats`,
//! `policy_prediction_errors` and the running-job reservation raise.
//!
//! - [`estimate`] (admission): while any signature is in fallback, every
//!   estimate returns to the static L0 reservation with that
//!   `fallback_reason`; otherwise a confident signature's learned
//!   reservation (memory from the P95, never the mean) replaces the static
//!   one. A low-confidence estimate keeps the static reservation, so it never
//!   raises concurrency (SRS 11.6).
//! - [`on_completion`] and [`on_meter_report`]: record the job's measured
//!   costs, prediction error and learning audit. A late native report refines
//!   an existing contribution and preserves its place in the EWMA. Jobs
//!   denied by the learning gate add no observations.
//! - [`on_running_sample`]: the TRF-016 raise and the AT-POL-02 fallback
//!   (`raise`). Nothing here signals or stops a job.
mod admitted;
mod raise;
mod read;
mod repo;
mod terminal;

pub use admitted::record_cpu_prediction;
pub use terminal::{
    on_completion, on_meter_report, record_terminal_disabled, terminal_was_disabled,
};

use crate::{
    jobs::JobResult,
    learning::{admission::Context, observe::RunningSample},
};
use arc_ipc::learning::LearningStats;
use arc_policy::learning::{LearningGate, Proposal};
use arc_traffic::Resources;
use rusqlite::Connection;

/// The reservation of the job at admission: `Learned` replaces the static
/// class reservation (memory from the P95, never the mean), `Fallback`
/// returns to it with a `fallback_reason`.
pub fn estimate(connection: &Connection, context: &Context<'_>) -> JobResult<Proposal<Resources>> {
    let tuning = context.tuning;
    let key = context.signature.key();
    let fixed = context.policy.class(context.signature.class).reservation;
    let row = repo::load(connection, &key)?;
    let with_reservations = |mut evidence: arc_policy::learning::LearnedEvidence,
                             after: Resources| {
        evidence.reservation_memory_before_bytes = Some(fixed.memory_bytes);
        evidence.reservation_memory_after_bytes = Some(after.memory_bytes);
        evidence.reservation_cpu_before_millis = Some(fixed.cpu_millis);
        evidence.reservation_cpu_after_millis = Some(after.cpu_millis);
        evidence
    };
    if let Some((_, reason)) = repo::active_fallback(connection)? {
        let mut evidence = repo::evidence(&key, row.as_ref(), tuning);
        evidence.fallback_reason = Some(reason);
        return Ok(Proposal::Fallback {
            evidence: with_reservations(evidence, fixed),
        });
    }
    let Some(row) = row else {
        return Ok(Proposal::Static);
    };
    let Some(value) = row.stats.reservation(fixed, context.policy.budget, tuning) else {
        return Ok(Proposal::Static);
    };
    let evidence = repo::evidence(&key, Some(&row), tuning);
    Ok(Proposal::Learned {
        value,
        evidence: with_reservations(evidence, value),
    })
}

/// TRF-016: raise a running job's active reservation to its observed RSS
/// when that exceeds it. Never signals the job.
pub fn on_running_sample(connection: &Connection, sample: &RunningSample<'_>) -> JobResult<()> {
    raise::on_running_sample(connection, sample)
}

/// `policy.learning_stats` (`arcctl policy learning --json`).
pub fn read(connection: &Connection, gate: LearningGate, now_ms: u64) -> JobResult<LearningStats> {
    read::read(connection, gate, now_ms)
}

#[cfg(test)]
mod tests;
