//! Expected-time backfill (TRF-022) at the oldest waiter's aged turn.
//!
//! Once two later grants passed the oldest waiter, the size-based
//! preferences may no longer pass it (TRF-013, unchanged). While it cannot
//! fit, a queued short job may still start ahead of it, but only when the
//! short job's expected completion fits before the earliest time the waiter
//! can start: the waiter's start is found by releasing the running jobs in
//! order of their expected completions (`arc_policy::learning::backfill`).
//! Each expected duration is the learned P95 when confidence allows, else
//! the static class estimate (`crate::learning::backfill`). Passing the aged
//! waiter is a learned decision: it needs the short job's confident learned
//! estimate (SRS 11.6, low confidence never raises concurrency), so with a
//! static estimate the aged L0 turn holds. Otherwise the short job waits.
//! Both times and the estimate basis are recorded with the decision, and
//! with a refused candidate's wait.
use super::{fits, representative, safety::Safety, vendor_permitted, Queued, VendorTurn};
use crate::jobs::{JobError, JobResult};
use arc_policy::learning::{backfill as rules, LearnedEvidence};
use arc_traffic::{Active, Policy, Resources, TrafficClass};
use rusqlite::Connection;

/// The evaluated candidates of one attempt: the admitted one's evidence and
/// each refused candidate's (by queue sequence).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::jobs::traffic) struct Expected {
    pub admitted: Option<LearnedEvidence>,
    pub refused: Vec<(u64, LearnedEvidence)>,
}

pub(super) struct Found {
    pub index: Option<usize>,
    pub expected: Expected,
}

fn class_of(tag: &str) -> Option<TrafficClass> {
    Some(match tag {
        "BUILD" => TrafficClass::Build,
        "TEST" => TrafficClass::Test,
        "LINT" => TrafficClass::Lint,
        "TYPECHECK" => TrafficClass::Typecheck,
        _ => return None,
    })
}

/// The running short jobs with their expected completions.
fn running(connection: &Connection, now_ms: u64) -> JobResult<Vec<rules::Running>> {
    let mut statement = connection.prepare(
        "SELECT p.job_id,j.job_class,p.reserved_at,p.cpu_millis_est,p.memory_bytes_est
         FROM permits p JOIN jobs j ON j.id=p.job_id
         WHERE p.state='ACTIVE' AND j.job_class IN ('BUILD','TEST','LINT','TYPECHECK')",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let unsigned = |value: i64| u64::try_from(value).map_err(|_| JobError::StorageFailure);
    rows.into_iter()
        .map(|(job_id, tag, start, cpu, memory)| {
            let class = class_of(&tag).ok_or(JobError::StorageFailure)?;
            let estimate = crate::learning::backfill::expected(connection, &job_id, class)?;
            Ok(rules::Running {
                class,
                reservation: Resources {
                    cpu_millis: unsigned(cpu)?,
                    memory_bytes: unsigned(memory)?,
                },
                completion_at_ms: rules::completion_at_ms(
                    unsigned(start)?,
                    estimate.expected.duration_ms,
                    now_ms,
                ),
            })
        })
        .collect()
}

/// Walk the queue behind the oldest waiter (`queue[0]`, which cannot fit)
/// for the first eligible short job whose expected completion fits.
pub(super) fn backfill(
    connection: &Connection,
    queue: &[Queued],
    vendors: &[VendorTurn<'_>],
    safe: &[Safety],
    active: Active,
    policies: &[Policy],
    now_ms: u64,
) -> JobResult<Found> {
    let mut found = Found {
        index: None,
        expected: Expected::default(),
    };
    let eligible = |index: usize| {
        let item = &queue[index];
        representative(queue, index, false)
            && fits(item, active, &policies[index])
            && vendor_permitted(item, vendors)
            && safe[index].allowed()
    };
    let candidates: Vec<usize> = (1..queue.len()).filter(|&index| eligible(index)).collect();
    if candidates.is_empty() {
        return Ok(found);
    }
    let running = running(connection, now_ms)?;
    let waiter_fits = |state: Active| fits(&queue[0], state, &policies[0]);
    let Some(start) = rules::earliest_start_ms(active, &running, waiter_fits, now_ms) else {
        return Ok(found);
    };
    for index in candidates {
        let item = &queue[index];
        let class = class_of(&item.class).ok_or(JobError::StorageFailure)?;
        let estimate = crate::learning::backfill::expected(connection, &item.job_id, class)?;
        let completion = now_ms.saturating_add(estimate.expected.duration_ms);
        let evidence = estimate.evidence(completion, start);
        if rules::may_pass(estimate.expected.basis, completion, start) {
            found.index = Some(index);
            found.expected.admitted = Some(evidence);
            return Ok(found);
        }
        found.expected.refused.push((item.sequence, evidence));
    }
    Ok(found)
}
