//! The running-sample handler (Lane A): the TRF-016 reservation raise and
//! the AT-POL-02 under-prediction fallback.
//!
//! - **Raise** (whatever the learning gate: a measurement, not a learned
//!   value): when the job's measured tree RSS exceeds its ACTIVE permit's
//!   memory reservation, the reservation becomes the observed value. The
//!   existing budget check (`jobs::traffic::store::active`) then counts it,
//!   so new memory-intensive jobs wait on the memory budget. The raise is
//!   audited (`policy.changed`, `reservation_raised`) and recorded as a
//!   `preserve` decision of the job. The job is never signalled.
//! - **Fallback** (learning ON only): a job admitted with a learned
//!   reservation whose measured RSS exceeds that prediction while the Meter
//!   reads Critical puts its signature in fallback with
//!   `under_prediction_critical`; every learned estimate then returns to the
//!   static L0 reservation (`super::estimate`). Running jobs keep running.
use super::{admitted, repo};
use crate::{
    jobs::JobResult,
    learning::{self, observe::RunningSample},
};
use arc_core::meter::MemoryPressure;
use arc_policy::{
    learning::{FallbackReason, LearningReason},
    DecisionKind, NegotiatedReason,
};
use rusqlite::{params, Connection};

pub(super) fn on_running_sample(
    connection: &Connection,
    sample: &RunningSample<'_>,
) -> JobResult<()> {
    let observed = match (sample.tree_rss_bytes, sample.peak_rss_bytes) {
        (Some(a), Some(b)) => a.max(b),
        (Some(v), None) | (None, Some(v)) => v,
        (None, None) => return Ok(()),
    };
    let job_id = sample.job.job_id.as_str();
    let key = sample.signature.key();
    let row = repo::load(connection, &key)?;
    raise(connection, sample, observed, &key, row.as_ref())?;
    if sample.gate.learning_active()
        && sample.host.memory_pressure == Some(MemoryPressure::Critical)
    {
        let facts = admitted::admitted(connection, job_id)?;
        let under = facts.learned
            && facts
                .predicted_memory_bytes
                .is_some_and(|predicted| observed > predicted);
        if under {
            fall_back(connection, sample, observed, &key, facts, row)?;
        }
    }
    Ok(())
}

fn raise(
    connection: &Connection,
    sample: &RunningSample<'_>,
    observed: u64,
    key: &str,
    row: Option<&repo::StatsRow>,
) -> JobResult<()> {
    let job_id = sample.job.job_id.as_str();
    let Some(permit) = admitted::active_permit(connection, job_id)? else {
        return Ok(());
    };
    let value = observed.min(i64::MAX as u64);
    if value <= permit.memory_bytes {
        return Ok(());
    }
    let changed = connection.execute(
        "UPDATE permits SET memory_bytes_est=?2
         WHERE job_id=?1 AND state='ACTIVE' AND memory_bytes_est<?2",
        params![job_id, value as i64],
    )?;
    if changed != 1 {
        return Ok(());
    }
    let mut evidence = repo::evidence(key, row, sample.tuning);
    evidence.reservation_memory_before_bytes = Some(permit.memory_bytes);
    evidence.reservation_memory_after_bytes = Some(value);
    evidence.reservation_cpu_before_millis = Some(permit.cpu_millis);
    evidence.reservation_cpu_after_millis = Some(permit.cpu_millis);
    evidence.pressure = sample.host.memory_pressure;
    learning::audit(
        connection,
        LearningReason::ReservationRaised,
        &evidence,
        sample.now_ms,
    )?;
    if let Some(effective) = crate::policy::learned::last_effective(connection)? {
        crate::policy::learned::record(
            connection,
            &sample.job.job_id,
            &effective,
            DecisionKind::Preserve,
            NegotiatedReason::Learning(LearningReason::ReservationRaised),
            Some(&evidence),
            permit.generation,
            sample.now_ms,
        )?;
        // NFR-028: while learning is active this decision carries the power
        // hold too; with learning OFF the power input stays frozen.
        let hold = learning::power::current().primary();
        if let (true, Some(hold)) = (sample.gate.learning_active(), hold) {
            learning::power::stamp_decision(connection, sample.job.job_id.as_str(), hold)?;
        }
    }
    Ok(())
}

fn fall_back(
    connection: &Connection,
    sample: &RunningSample<'_>,
    observed: u64,
    key: &str,
    facts: admitted::Admitted,
    row: Option<repo::StatsRow>,
) -> JobResult<()> {
    let reason = FallbackReason::UnderPredictionCritical;
    let changed = connection.execute(
        "UPDATE policy_learning_stats SET fallback_reason=?2,fallback_at_ms=?3,updated_at_ms=?3
         WHERE signature_key=?1 AND fallback_reason IS NULL",
        params![key, repo::fallback_tag(reason)?, sample.now_ms as i64],
    )?;
    if changed != 1 {
        return Ok(());
    }
    let mut evidence = repo::evidence(key, row.as_ref(), sample.tuning);
    evidence.fallback_reason = Some(reason);
    evidence.reservation_memory_before_bytes = facts.predicted_memory_bytes;
    evidence.reservation_memory_after_bytes = Some(observed);
    evidence.pressure = Some(MemoryPressure::Critical);
    learning::audit(
        connection,
        LearningReason::FallbackL0,
        &evidence,
        sample.now_ms,
    )
}
