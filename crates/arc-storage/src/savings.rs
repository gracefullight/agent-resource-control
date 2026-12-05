//! Explicit observations are immutable redacted audit events on the single
//! writer. The bounded lookup never infers a baseline from job history.
use crate::jobs::{JobError, JobResult};
use arc_ipc::meter::savings::{
    self, ComparisonObservation, ComparisonRequest, ObservationMode, PerformanceEstimate,
    ReclaimAvailability, SavingsReport, MAX_SAFE_INTEGER,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

const EVENT: &str = "savings.observation.v1";
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

pub fn record(
    connection: &mut Connection,
    observation: &ComparisonObservation,
    now: u64,
) -> JobResult<()> {
    if !observation.is_valid() || now > MAX_SAFE_INTEGER || observation.finished_at_ms > now {
        return Err(JobError::InvalidRequest);
    }
    let payload = serde_json::to_string(observation).map_err(|_| JobError::InvalidRequest)?;
    if payload.len() > savings::MAX_BYTES {
        return Err(JobError::InvalidRequest);
    }
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: Option<(String, Option<String>)> = tx
        .query_row(
            "SELECT event_type,payload_redacted_json FROM audit_events WHERE id=?1",
            [&observation.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match existing {
        Some((event, old)) if event == EVENT && old.as_deref() == Some(payload.as_str()) => (),
        Some(_) => return Err(JobError::Conflict),
        None => {
            if let Some(id) = &observation.managed_job_id {
                let id = arc_ipc::jobs::JobId::try_from(id.clone())
                    .map_err(|_| JobError::InvalidRequest)?;
                let job = crate::jobs::get(&tx, &id)?.ok_or(JobError::InvalidRequest)?;
                let outcome = match (&observation.outcome, &job.outcome) {
                    (
                        arc_ipc::meter::TerminalOutcome::Exited { code: a },
                        Some(arc_ipc::jobs::Outcome::Exited { code: b }),
                    ) => a == b,
                    (
                        arc_ipc::meter::TerminalOutcome::Signaled {
                            signal: a,
                            core_dumped: ca,
                        },
                        Some(arc_ipc::jobs::Outcome::Signaled {
                            signal: b,
                            core_dumped: cb,
                        }),
                    ) => a == b && ca == cb,
                    _ => false,
                };
                if !outcome
                    || job.child.is_none()
                    || job.registered_at_ms < observation.started_at_ms
                    || job
                        .completed_at_ms
                        .is_none_or(|end| end > observation.finished_at_ms)
                {
                    return Err(JobError::InvalidRequest);
                }
            }
            tx.execute("INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at) VALUES(?1,'INFO',?2,?1,?3,?4)", params![observation.id, EVENT, payload, now as i64])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// At most 128 newest observation events are eligible for explicit or latest
/// comparisons. An expired, corrupt or missing event cannot become a baseline.
pub fn report(
    connection: &mut Connection,
    query: Option<&ComparisonRequest>,
    now: u64,
) -> JobResult<SavingsReport> {
    if now > MAX_SAFE_INTEGER || query.is_some_and(|q| !q.is_valid()) {
        return Err(JobError::InvalidRequest);
    }
    let tx = connection.transaction()?;
    let mut stmt = tx.prepare("SELECT id,payload_redacted_json FROM audit_events WHERE event_type=?1 ORDER BY rowid DESC LIMIT 128")?;
    let rows = stmt.query_map([EVENT], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    let mut baseline = None;
    let mut observation = None;
    let mut invalid = false;
    for row in rows {
        let (id, payload) = row?;
        let parsed = payload
            .as_deref()
            .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
            .and_then(|v| savings::decode_observation(&v).ok())
            .filter(|o| o.id == id && o.finished_at_ms <= now);
        if let Some(q) = query {
            if id == q.baseline_id {
                invalid |= parsed.is_none();
                baseline = parsed.clone();
            }
            if id == q.observation_id {
                invalid |= parsed.is_none();
                observation = parsed;
            }
        } else if let Some(value) = parsed {
            match value.mode {
                ObservationMode::Off if baseline.is_none() => baseline = Some(value),
                ObservationMode::On if observation.is_none() => observation = Some(value),
                _ => (),
            }
        } else {
            invalid = true;
        }
    }
    drop(stmt);
    let estimate = match (baseline, observation) {
        _ if invalid => PerformanceEstimate::Unavailable {
            reason: "invalid_observation".into(),
        },
        (None, _) => PerformanceEstimate::Unavailable {
            reason: "missing_baseline".into(),
        },
        (_, None) => PerformanceEstimate::Unavailable {
            reason: "missing_observation".into(),
        },
        (Some(b), Some(o)) => savings::estimate(&b, &o),
    };
    let from = now.saturating_sub(DAY_MS);
    let (eligible, measured, bytes, partial): (i64, i64, Option<i64>, i64) = tx.query_row(
        "SELECT count(*), count(CASE WHEN typeof(reclaimed_allocated_bytes)='integer' AND reclaimed_allocated_bytes BETWEEN 0 AND ?3 THEN 1 END), \
         sum(CASE WHEN typeof(reclaimed_allocated_bytes)='integer' AND reclaimed_allocated_bytes BETWEEN 0 AND ?3 THEN reclaimed_allocated_bytes END), \
         count(CASE WHEN state='PARTIAL_FAILURE' THEN 1 END) \
         FROM gc_operations WHERE typeof(ended_at)='integer' AND ended_at>=?1 AND ended_at<?2 AND state IN ('RECLAIMED','PARTIAL_FAILURE')",
        params![from as i64, now as i64, MAX_SAFE_INTEGER as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let eligible = u64::try_from(eligible).map_err(|_| JobError::StorageFailure)?;
    let measured = u64::try_from(measured).map_err(|_| JobError::StorageFailure)?;
    let bytes = bytes
        .map(u64::try_from)
        .transpose()
        .map_err(|_| JobError::StorageFailure)?;
    if eligible > MAX_SAFE_INTEGER || bytes.is_some_and(|b| b > MAX_SAFE_INTEGER) {
        return Err(JobError::StorageFailure);
    }
    let (availability, reason) = if measured == 0 {
        (
            ReclaimAvailability::Unavailable,
            Some("no_recorded_reclaim".into()),
        )
    } else if measured < eligible || partial > 0 {
        (
            ReclaimAvailability::Partial,
            Some("incomplete_records".into()),
        )
    } else {
        (ReclaimAvailability::Complete, None)
    };
    Ok(SavingsReport {
        estimate,
        reclaimed_bytes: bytes,
        reclaimed_label: bytes.map(|_| "Measured".into()),
        reclaimed_availability: availability,
        reclaimed_reason: reason,
        reclaimed_measured_operations: measured,
        reclaimed_eligible_operations: eligible,
        reclaimed_from_ms: from,
        reclaimed_to_ms: now,
    })
}

#[cfg(test)]
#[path = "savings/tests.rs"]
mod tests;
