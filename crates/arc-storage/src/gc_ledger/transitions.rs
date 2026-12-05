//! Ledger transitions after discovery (SRS 12.11): protect, eligible,
//! claim, revalidated, deleting, verified and fail.
use super::*;
fn transition(
    connection: &Connection,
    id: &str,
    from: GcState,
    to: GcState,
    now: u64,
) -> JobResult<bool> {
    Ok(connection.execute(
        concat!(
            "UPDATE gc_operations SET state=?3,updated_at=?4 WHERE id=?1 AND state=?2 AND ",
            crate::ledger_kind!(),
            " IS NOT NULL"
        ),
        params![id, from.as_str(), to.as_str(), now as i64],
    )? == 1)
}

/// Record a protection found while scanning (DISCOVERED or ELIGIBLE): the
/// row returns to DISCOVERED with the reason, and `gc.candidate.protected`
/// is written. The next pass re-evaluates it.
pub fn protect(connection: &Connection, id: &str, reason: &str, now: u64) -> JobResult<LedgerRow> {
    valid_now(now)?;
    if reason.is_empty() || reason.len() > 128 {
        return Err(JobError::InvalidRequest);
    }
    atomic(connection, || {
        let row = required(connection, id)?;
        if !matches!(row.state, GcState::Discovered | GcState::Eligible) {
            return Err(JobError::InvalidTransition);
        }
        connection.execute(
            "UPDATE gc_operations SET state='DISCOVERED',protection_reason=?2,updated_at=?3 WHERE id=?1",
            params![id, reason, now as i64],
        )?;
        let row = required(connection, id)?;
        audit_row(
            connection,
            Class::GcCandidateProtected,
            Severity::Info,
            &row,
            json!({"reason": reason}),
            now,
        )?;
        Ok(row)
    })
}

/// DISCOVERED -> ELIGIBLE: every inactivity condition held. Not destructive;
/// allowed in scan-only mode.
pub fn eligible(connection: &Connection, id: &str, now: u64) -> JobResult<bool> {
    valid_now(now)?;
    atomic(connection, || {
        Ok(connection.execute(
            concat!(
                "UPDATE gc_operations SET state='ELIGIBLE',updated_at=?2 WHERE id=?1 AND state='DISCOVERED'
             AND protection_reason IS NULL AND ",
                crate::ledger_kind!(),
                " IS NOT NULL"
            ),
            params![id, now as i64],
        )? == 1)
    })
}

/// ELIGIBLE -> CLAIMED, only while [`sweep_switch::gate`] allows deletion.
/// Exactly one caller can win a row.
pub fn claim(connection: &Connection, id: &str, now: u64) -> JobResult<Claim> {
    valid_now(now)?;
    atomic(connection, || {
        let gate = sweep_switch::gate(connection)?;
        if !gate.allows_deletion() {
            return Ok(Claim::Gated(gate));
        }
        Ok(
            if transition(connection, id, GcState::Eligible, GcState::Claimed, now)? {
                Claim::Claimed
            } else {
                Claim::Lost
            },
        )
    })
}

/// CLAIMED -> REVALIDATED: identity, filesystem and activity checked again
/// just before deletion (SWP-012).
pub fn revalidated(connection: &Connection, id: &str, now: u64) -> JobResult<bool> {
    valid_now(now)?;
    atomic(connection, || {
        transition(connection, id, GcState::Claimed, GcState::Revalidated, now)
    })
}

/// REVALIDATED -> DELETING with `gc.delete.started`, re-reading the gate so a
/// switch turned OFF after the claim still stops the delete.
pub fn deleting(connection: &Connection, id: &str, now: u64) -> JobResult<Claim> {
    valid_now(now)?;
    atomic(connection, || {
        let gate = sweep_switch::gate(connection)?;
        if !gate.allows_deletion() {
            return Ok(Claim::Gated(gate));
        }
        if !transition(connection, id, GcState::Revalidated, GcState::Deleting, now)? {
            return Ok(Claim::Lost);
        }
        connection.execute(
            "UPDATE gc_operations SET started_at=?2 WHERE id=?1",
            params![id, now as i64],
        )?;
        let row = required(connection, id)?;
        audit_row(
            connection,
            Class::GcDeleteStarted,
            Severity::Info,
            &row,
            json!({}),
            now,
        )?;
        Ok(Claim::Claimed)
    })
}

/// DELETING -> VERIFIED with the measured reclaimed bytes and
/// `gc.delete.completed`.
pub fn verified(
    connection: &Connection,
    id: &str,
    reclaimed_bytes: u64,
    now: u64,
) -> JobResult<LedgerRow> {
    verified_with(connection, id, reclaimed_bytes, json!({}), now)
}

/// [`verified`] with `extra` fields in its `gc.delete.completed` row (the
/// measured before/after amounts of `outcomes::reclaimed`).
pub(super) fn verified_with(
    connection: &Connection,
    id: &str,
    reclaimed_bytes: u64,
    extra: Value,
    now: u64,
) -> JobResult<LedgerRow> {
    valid_now(now)?;
    atomic(connection, || {
        if !transition(connection, id, GcState::Deleting, GcState::Verified, now)? {
            return Err(JobError::InvalidTransition);
        }
        connection.execute(
            "UPDATE gc_operations SET ended_at=?2,reclaimed_allocated_bytes=?3,attempt_count=0,
             next_attempt_at=NULL WHERE id=?1",
            params![id, now as i64, reclaimed_bytes.min(i64::MAX as u64) as i64],
        )?;
        let row = required(connection, id)?;
        let mut payload = json!({"reclaimed_bytes": reclaimed_bytes});
        merge(&mut payload, extra);
        audit_row(
            connection,
            Class::GcDeleteCompleted,
            Severity::Info,
            &row,
            payload,
            now,
        )?;
        Ok(row)
    })
}

/// Any claimed or eligible state -> FAILED. A protection is audited as
/// `gc.candidate.protected` and re-evaluated by the next pass; an error is
/// audited as `gc.delete.failed`, counted and backed off, and is not
/// retried after [`MAX_ATTEMPTS`].
pub fn fail(
    connection: &Connection,
    id: &str,
    failure: &Failure,
    now: u64,
) -> JobResult<LedgerRow> {
    fail_with(connection, id, failure, Detail::default(), now)
}

/// How [`fail_with`] differs from [`fail`] (`outcomes::failed`).
#[derive(Debug, Default)]
pub(super) struct Detail {
    /// Extra fields of the failure's audit row.
    pub(super) extra: Option<Value>,
    /// A counted error that touched nothing (a safety-validator failure) is
    /// re-evaluated by the next pass instead of waiting for the backoff;
    /// [`MAX_ATTEMPTS`] still ends its retries.
    pub(super) retry_next_pass: bool,
}

fn merge(payload: &mut Value, extra: Value) {
    if let (Value::Object(target), Value::Object(source)) = (payload, extra) {
        target.extend(source);
    }
}

/// [`fail`] with a [`Detail`].
pub(super) fn fail_with(
    connection: &Connection,
    id: &str,
    failure: &Failure,
    detail: Detail,
    now: u64,
) -> JobResult<LedgerRow> {
    valid_now(now)?;
    atomic(connection, || {
        let row = required(connection, id)?;
        if !matches!(row.state, GcState::Eligible) && !row.state.in_flight() {
            return Err(JobError::InvalidTransition);
        }
        let (class, severity, extra) = match failure {
            Failure::Protected(reason) => {
                if reason.is_empty() || reason.len() > 128 {
                    return Err(JobError::InvalidRequest);
                }
                connection.execute(
                    "UPDATE gc_operations SET state='FAILED',protection_reason=?2,error_code=?2,
                     next_attempt_at=?3,ended_at=?3,updated_at=?3 WHERE id=?1",
                    params![id, reason, now as i64],
                )?;
                (
                    Class::GcCandidateProtected,
                    Severity::Info,
                    json!({"reason": reason}),
                )
            }
            Failure::Error {
                code,
                reclaimed_bytes,
            } => {
                if code.is_empty() || code.len() > 128 {
                    return Err(JobError::InvalidRequest);
                }
                let attempts = row.attempt_count.saturating_add(1);
                let delay = if detail.retry_next_pass {
                    0
                } else {
                    backoff_ms(attempts)
                };
                let next =
                    (attempts < MAX_ATTEMPTS).then(|| now.saturating_add(delay).min(MAX_MS) as i64);
                connection.execute(
                    "UPDATE gc_operations SET state='FAILED',error_code=?2,protection_reason=NULL,
                     attempt_count=?3,next_attempt_at=?4,ended_at=?5,updated_at=?5,
                     reclaimed_allocated_bytes=?6 WHERE id=?1",
                    params![
                        id,
                        code,
                        attempts as i64,
                        next,
                        now as i64,
                        reclaimed_bytes.map(|v| v.min(i64::MAX as u64) as i64)
                    ],
                )?;
                (
                    Class::GcDeleteFailed,
                    Severity::Warn,
                    json!({"error_code": code, "attempt": attempts, "retry": next.is_some(), "reclaimed_bytes": reclaimed_bytes}),
                )
            }
        };
        let row = required(connection, id)?;
        let mut extra = extra;
        if let Some(more) = detail.extra {
            merge(&mut extra, more);
        }
        audit_row(connection, class, severity, &row, extra, now)?;
        Ok(row)
    })
}
