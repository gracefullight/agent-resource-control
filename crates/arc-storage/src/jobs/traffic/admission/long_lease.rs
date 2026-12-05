//! DEV_SERVER and WATCH long-lease admission (TRF-019; SRS §8.1 L649-650,
//! §9.11 L991), inside the same IMMEDIATE transaction as every grant.
//!
//! Called from `try_grant` for a QUEUED long-lease entry after the Governor
//! and memory-pressure checks, before the short-job queue is consulted. The
//! lease has its own per-class FIFO (the oldest QUEUED entry of the same
//! class) and window (`arc_traffic::long_lease`), and is never counted in
//! `store::active`, so it never occupies a BUILD, TEST, LINT or TYPECHECK
//! window or the shared budget. A WATCH start beyond its start-rate burst
//! is held QUEUED by the existing bucket (`start_rate::hold`, recorded as
//! `wait`/`fifo` with the raw reason `start_rate`) and granted by a later
//! poll once its token is due. The permit is the ordinary `permits` row, so
//! completion, cancellation and recovery release it exactly once on the
//! existing lifecycle paths. Long-lease grants write no fair-scheduling
//! marker: they never pass a short-job waiter.
use super::{claim, store, Admission, JobResult, Reply, WaitReason, D, E, K};
use arc_ipc::jobs::JobSnapshot;
use arc_traffic::{long_lease, Decision};
use rusqlite::{params, Connection, OptionalExtension};

/// `Some(reply)` for a long-lease entry, `None` for every other record.
pub(super) fn try_grant(
    connection: &Connection,
    job: &JobSnapshot,
    e: &store::Entry,
    admission: &Admission<'_>,
) -> JobResult<Option<Reply>> {
    let Some(class) = long_lease::class(&job.classification) else {
        return Ok(None);
    };
    let head: i64 = connection.query_row(
        "SELECT MIN(t.sequence) FROM traffic_entries t JOIN jobs j ON j.id=t.job_id
         WHERE t.state='QUEUED' AND j.job_class=?1",
        [class.tag()],
        |row| row.get(0),
    )?;
    let head = u64::try_from(head).map_err(|_| E::StorageFailure)?;
    let leases = store::leases(connection)?;
    let decision = long_lease::decide(
        job.classification,
        leases,
        admission.policy,
        head == e.sequence,
    )
    .map_err(|_| E::InvalidRequest)?;
    let reservation = match decision {
        Decision::Wait(reason) => {
            let recorded = match reason {
                WaitReason::Fifo => D::Fifo,
                WaitReason::ClassWindow => D::ClassWindow,
                _ => return Err(E::StorageFailure),
            };
            crate::policy::record(
                connection,
                &job.job_id,
                admission.effective,
                K::Wait,
                recorded,
                None,
                admission.now,
            )?;
            return store::result(connection, &job.job_id, job, e, reason).map(Some);
        }
        Decision::Lease {
            class: admitted,
            reservation,
        } if admitted == class => reservation,
        _ => return Err(E::StorageFailure),
    };
    let candidate = super::super::start_rate::Candidate {
        job,
        sequence: e.sequence,
        queued_at_ms: e.queued_at,
        class: super::super::start_rate::Bucket::Lease(class),
        policy: admission.policy,
        effective: admission.effective,
        now_ms: admission.now,
    };
    if let Some(held) = super::super::start_rate::hold(connection, &candidate)? {
        return Ok(Some(held));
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
    let stored = connection.execute(
        "INSERT INTO permits(id,job_id,state,cpu_cores_est,memory_bytes_est,reserved_at,cpu_millis_est,generation) VALUES (?1,?1,'ACTIVE',?2,?3,?4,?5,?6) ON CONFLICT(job_id) DO UPDATE SET state='ACTIVE',cpu_cores_est=excluded.cpu_cores_est,memory_bytes_est=excluded.memory_bytes_est,reserved_at=excluded.reserved_at,released_at=NULL,cpu_millis_est=excluded.cpu_millis_est,generation=excluded.generation WHERE permits.state='RELEASED'",
        params![
            job.job_id.as_str(),
            reservation.cpu_millis as f64 / 1000.0,
            reservation.memory_bytes as i64,
            admission.now as i64,
            reservation.cpu_millis as i64,
            generation as i64
        ],
    )?;
    if stored != 1 {
        return Err(E::Conflict);
    }
    connection.execute(
        "UPDATE traffic_entries SET state='RESERVED',granted_at_ms=?2,generation=?4,context=?3 WHERE job_id=?1 AND state='QUEUED'",
        params![
            job.job_id.as_str(),
            admission.now as i64,
            admission.context.as_str(),
            generation as i64
        ],
    )?;
    let mut claimed = job.clone();
    claim(connection, &mut claimed, admission.now)?;
    let granted = store::entry(connection, &job.job_id)?.ok_or(E::StorageFailure)?;
    crate::policy::record(
        connection,
        &job.job_id,
        admission.effective,
        K::Admit,
        D::Admitted,
        Some(generation),
        admission.now,
    )?;
    store::result(
        connection,
        &job.job_id,
        &claimed,
        &granted,
        WaitReason::Fifo,
    )
    .map(Some)
}
