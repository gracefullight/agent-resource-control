//! The recorded outcome of one window and budget decision of `try_grant`:
//! a wait, or the start-rate check and the permit of an admission.
//!
//! The permit always holds the job's own (learned or static) reservation,
//! never the foreground headroom its decision kept free (POL-008). An
//! expected-time backfill (TRF-022) is recorded with its reason and both
//! times; a refused candidate's wait records the same two times.
use super::super::fair_head::Head;
use super::{claim, store, Admission, JobResult};
use crate::jobs::JobError as E;
use crate::learning::admission::Attempt;
use arc_ipc::{
    jobs::JobSnapshot,
    traffic::{JobResult as Reply, WaitReason},
};
use arc_policy::{learning::LearningReason, DecisionKind as K, NegotiatedReason as N};
use arc_traffic::TrafficClass;
use rusqlite::{params, Connection, OptionalExtension};

pub(super) fn wait(
    connection: &Connection,
    job: &JobSnapshot,
    e: &store::Entry,
    admission: &Admission<'_>,
    learned: &Attempt,
    head: &Head,
    reason: WaitReason,
) -> JobResult<Reply> {
    let recorded = head.recorded(e.sequence, reason);
    match head.refused(e.sequence) {
        Some(evidence) => crate::policy::learned::record(
            connection,
            &job.job_id,
            admission.effective,
            K::Wait,
            N::Recorded(recorded),
            Some(evidence),
            None,
            admission.now,
        )?,
        None => learned.record_wait(connection, recorded)?,
    }
    store::result(connection, &job.job_id, job, e, reason)
}

pub(super) fn admit(
    connection: &Connection,
    job: &JobSnapshot,
    e: &store::Entry,
    admission: &Admission<'_>,
    learned: &Attempt,
    head: &Head,
    class: TrafficClass,
) -> JobResult<Reply> {
    // The job's own reservation, without any kept foreground headroom.
    let (_, config) = store::policy_class(class, learned.policy());
    let reservation = config.reservation;
    let candidate = super::super::start_rate::Candidate {
        job,
        sequence: e.sequence,
        queued_at_ms: e.queued_at,
        class: class.into(),
        policy: admission.policy,
        effective: admission.effective,
        now_ms: admission.now,
    };
    if let Some(held) = super::super::start_rate::hold(connection, &candidate)? {
        return Ok(held);
    }
    let previous: Option<i64> = connection
        .query_row(
            "SELECT generation FROM permits WHERE job_id=?1",
            [job.job_id.as_str()],
            |r| r.get(0),
        )
        .optional()?;
    let generation = previous
        .map_or(Some(e.sequence), |n| u64::try_from(n).ok()?.checked_add(1))
        .filter(|n| *n <= arc_ipc::governor::MAX_SAFE_INTEGER)
        .ok_or(E::StorageFailure)?;
    let stored=connection.execute("INSERT INTO permits(id,job_id,state,cpu_cores_est,memory_bytes_est,reserved_at,cpu_millis_est,generation) VALUES (?1,?1,'ACTIVE',?2,?3,?4,?5,?6) ON CONFLICT(job_id) DO UPDATE SET state='ACTIVE',cpu_cores_est=excluded.cpu_cores_est,memory_bytes_est=excluded.memory_bytes_est,reserved_at=excluded.reserved_at,released_at=NULL,cpu_millis_est=excluded.cpu_millis_est,generation=excluded.generation WHERE permits.state='RELEASED'", params![job.job_id.as_str(), reservation.cpu_millis as f64 / 1000.0, reservation.memory_bytes as i64, admission.now as i64, reservation.cpu_millis as i64, generation as i64])?;
    if stored != 1 {
        return Err(E::Conflict);
    }
    super::super::scheduling::record_grant(connection, &job.job_id, generation, admission.now)?;
    connection.execute("UPDATE traffic_entries SET state='RESERVED',granted_at_ms=?2,generation=?4,context=?3 WHERE job_id=?1 AND state='QUEUED'", params![job.job_id.as_str(), admission.now as i64, admission.context.as_str(), generation as i64])?;
    let mut claimed = job.clone();
    claim(connection, &mut claimed, admission.now)?;
    let granted = store::entry(connection, &job.job_id)?.ok_or(E::StorageFailure)?;
    if let Some(evidence) = head.admitted(e.sequence) {
        crate::policy::learned::record(
            connection,
            &job.job_id,
            admission.effective,
            K::Admit,
            N::Learning(LearningReason::ExpectedTimeBackfill),
            Some(evidence),
            Some(generation),
            admission.now,
        )?;
    } else if let Some(reason) = head.reason {
        crate::policy::fairness::record(
            connection,
            &job.job_id,
            admission.effective,
            reason,
            learned.admit_evidence(),
            generation,
            admission.now,
        )?;
    } else {
        learned.record_admit(connection, generation)?;
    }
    crate::learning_stats::record_cpu_prediction(
        connection,
        &job.job_id,
        generation,
        learned.admit_evidence(),
    )?;
    store::result(
        connection,
        &job.job_id,
        &claimed,
        &granted,
        WaitReason::Fifo,
    )
}
