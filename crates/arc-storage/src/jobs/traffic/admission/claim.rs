use super::{codec, valid_now, IdentityObservation, JobResult, JobSnapshot, Phase, R, S, T};
use rusqlite::{params, Connection};

pub(super) fn claim(connection: &Connection, job: &mut JobSnapshot, now: u64) -> JobResult<()> {
    valid_now(now, Some(job))?;
    job.phase = Phase::Launching;
    job.launch_claimed_at_ms = Some(now);
    job.reason = R::ClaimedNotAttached;
    job.observation = IdentityObservation {
        target: T::None,
        status: S::NotAttached,
        observed_at_ms: now,
        reason: job.reason,
    };
    job.updated_at_ms = now;
    job.revision += 1;
    codec::write(connection, job, false)?;
    connection.execute(
        "UPDATE jobs SET reserved_at=?2 WHERE id=?1",
        params![job.job_id.as_str(), now as i64],
    )?;
    crate::jobs::transitions::audit_job(
        connection,
        crate::audit::Class::JobAdmitted,
        &job.job_id,
        None,
        now,
    )?;
    Ok(())
}
