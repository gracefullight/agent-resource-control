//! Lane C (task-2c; POL-013 item 1): recorded metrics before and after
//! learning, for `meter.learning_effect`. Read-only: nothing here writes a
//! learned value, and nothing claims an improvement.
//!
//! The split point:
//! - [`SplitKind::Activation`]: the newest recorded `learning.enabled`
//!   OFF→ON change (`policy.changed`). "Before" is every recorded row
//!   earlier than it; "after" runs from it to the first later ON→OFF change,
//!   or stays open while learning is still ON.
//! - otherwise [`SplitKind::PolicyVersion`]: the first recorded learned
//!   policy version (`policy_versions`, POL-012). "Before" is earlier,
//!   "after" is from its creation on.
//! - otherwise no split, and every cell is "no data".
//!
//! The reply also names the newest active learned version and the version a
//! rollback left (`rolled_back_from`).
//!
//! Each cell carries the count of recorded rows it was computed from; a cell
//! with none is `null` ("no data"), never 0:
//! - prediction error: mean absolute `rss_error_percent` of
//!   `policy_prediction_errors` (MET-028) by `recorded_at_ms`;
//! - jobs per core-hour: the MTR-017 arithmetic
//!   ([`crate::meter_core_hours`]) over jobs finished in the period; the
//!   count is the measured jobs;
//! - pressure events: recorded Warning or Critical memory
//!   `resource.pressure` audit rows; the count is the events themselves;
//! - swap events: running-job observations (`policy_job_observations`) whose
//!   swap grew, of the observations with a swap reading; the count is those
//!   observations;
//! - queue wait: mean `granted_at_ms - queued_at_ms` of admitted root
//!   Traffic entries by grant time.
use crate::jobs::{JobError, JobResult};
use crate::meter_core_hours;
use arc_ipc::meter::learning_effect::{
    BeforeAfter, EffectCell, EffectMetric, EffectRow, SplitKind, SplitPoint,
};
use rusqlite::{params, Connection, OptionalExtension};

/// Low 52 bits of an observation time; bit 52 is a consumption flag
/// (`adaptive_windows::store`).
const OBSERVATION_TIME_MASK: i64 = (1 << 52) - 1;

const NO_DATA: EffectCell = EffectCell {
    value: None,
    sample_count: 0,
};

/// `[start, end)` in Unix ms; `None` is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Period {
    start: Option<u64>,
    end: Option<u64>,
}

impl Period {
    fn bounds(self) -> (i64, i64) {
        let bound = |ms: u64| i64::try_from(ms).unwrap_or(i64::MAX);
        (
            self.start.map_or(i64::MIN, bound),
            self.end.map_or(i64::MAX, bound),
        )
    }
}

fn unsigned(n: i64) -> JobResult<u64> {
    u64::try_from(n).map_err(|_| JobError::StorageFailure)
}

/// The newest learning activation and the end of that active period.
fn activation(connection: &Connection) -> JobResult<Option<(u64, Option<u64>)>> {
    const CHANGE: &str = "event_type='policy.changed' AND entity_id='learning.enabled'";
    let found: Option<(i64, i64)> = connection
        .query_row(
            &format!(
                "SELECT rowid,created_at FROM audit_events WHERE {CHANGE}
                 AND json_extract(payload_redacted_json,'$.before.enabled')=0
                 AND json_extract(payload_redacted_json,'$.after.enabled')=1
                 ORDER BY rowid DESC LIMIT 1"
            ),
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((rowid, at)) = found else {
        return Ok(None);
    };
    let ended: Option<i64> = connection
        .query_row(
            &format!(
                "SELECT created_at FROM audit_events WHERE {CHANGE} AND rowid>?1
                 AND json_extract(payload_redacted_json,'$.before.enabled')=1
                 AND json_extract(payload_redacted_json,'$.after.enabled')=0
                 ORDER BY rowid LIMIT 1"
            ),
            [rowid],
            |row| row.get(0),
        )
        .optional()?;
    Ok(Some((unsigned(at)?, ended.map(unsigned).transpose()?)))
}

fn split(connection: &Connection) -> JobResult<Option<(SplitPoint, Period, Period)>> {
    if let Some((at, ended)) = activation(connection)? {
        let point = SplitPoint {
            kind: SplitKind::Activation,
            at_ms: at,
            policy_version_id: None,
        };
        let before = Period {
            start: None,
            end: Some(at),
        };
        let after = Period {
            start: Some(at),
            end: ended,
        };
        return Ok(Some((point, before, after)));
    }
    let first: Option<(i64, i64)> = connection
        .query_row(
            "SELECT id,created_at_ms FROM policy_versions ORDER BY created_at_ms,id LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((id, at)) = first else {
        return Ok(None);
    };
    let at = unsigned(at)?;
    let point = SplitPoint {
        kind: SplitKind::PolicyVersion,
        at_ms: at,
        policy_version_id: Some(unsigned(id)?),
    };
    let before = Period {
        start: None,
        end: Some(at),
    };
    let after = Period {
        start: Some(at),
        end: None,
    };
    Ok(Some((point, before, after)))
}

/// `(rows, value)` from one aggregate; `null` without rows.
fn cell(rows: i64, value: Option<f64>) -> JobResult<EffectCell> {
    let sample_count = unsigned(rows)?;
    if sample_count == 0 {
        return Ok(NO_DATA);
    }
    match value {
        Some(value) if value.is_finite() => Ok(EffectCell {
            value: Some(value),
            sample_count,
        }),
        _ => Err(JobError::StorageFailure),
    }
}

fn aggregate(connection: &Connection, sql: &str, period: Period) -> JobResult<(i64, Option<f64>)> {
    let (start, end) = period.bounds();
    Ok(connection.query_row(sql, params![start, end], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?)
}

fn swap_events(connection: &Connection, period: Period) -> JobResult<EffectCell> {
    let (start, end) = period.bounds();
    let (rows, grew): (i64, i64) = connection.query_row(
        "SELECT count(*),count(CASE WHEN max_swap_used_bytes>first_swap_used_bytes THEN 1 END)
         FROM policy_job_observations
         WHERE first_swap_used_bytes IS NOT NULL AND max_swap_used_bytes IS NOT NULL
           AND (updated_at_ms & ?3)>=?1 AND (updated_at_ms & ?3)<?2",
        params![start, end, OBSERVATION_TIME_MASK],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    cell(rows, Some(grew as f64))
}

fn measure(connection: &Connection, metric: EffectMetric, period: Period) -> JobResult<EffectCell> {
    let sql = match metric {
        EffectMetric::PredictionErrorPercent => {
            "SELECT count(rss_error_percent),avg(abs(rss_error_percent))
             FROM policy_prediction_errors WHERE recorded_at_ms>=?1 AND recorded_at_ms<?2"
        }
        EffectMetric::JobsPerCoreHour => {
            let tally = meter_core_hours::tally(connection, period.start, period.end)?;
            return Ok(match tally.measured_jobs {
                0 => NO_DATA,
                sample_count => EffectCell {
                    value: tally.jobs_per_core_hour,
                    sample_count,
                },
            });
        }
        EffectMetric::PressureEvents => {
            "SELECT count(*),CAST(count(*) AS REAL) FROM audit_events
             WHERE event_type='resource.pressure' AND entity_id='memory'
               AND json_extract(payload_redacted_json,'$.level') IN ('warning','critical')
               AND created_at>=?1 AND created_at<?2"
        }
        EffectMetric::SwapEvents => return swap_events(connection, period),
        EffectMetric::QueueWaitMs => {
            "SELECT count(*),avg(granted_at_ms-queued_at_ms) FROM traffic_entries
             WHERE granted_at_ms IS NOT NULL AND root_job_id IS NULL
               AND granted_at_ms>=?1 AND granted_at_ms<?2"
        }
    };
    let (rows, value) = aggregate(connection, sql, period)?;
    cell(rows, value)
}

pub fn read(connection: &Connection, _now_ms: u64) -> JobResult<BeforeAfter> {
    let active: Option<(i64, Option<i64>)> = connection
        .query_row(
            "SELECT id,rolled_back_from FROM policy_versions WHERE active=1
             ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (active_policy_version_id, rolled_back_from_id) = match active {
        Some((id, from)) => (Some(unsigned(id)?), from.map(unsigned).transpose()?),
        None => (None, None),
    };
    let split = split(connection)?;
    let metrics = EffectMetric::ALL
        .iter()
        .map(|&metric| {
            Ok(match split {
                Some((_, before, after)) => EffectRow {
                    metric,
                    before: measure(connection, metric, before)?,
                    after: measure(connection, metric, after)?,
                },
                None => EffectRow {
                    metric,
                    before: NO_DATA,
                    after: NO_DATA,
                },
            })
        })
        .collect::<JobResult<Vec<_>>>()?;
    Ok(BeforeAfter {
        split: split.map(|(point, _, _)| point),
        active_policy_version_id,
        rolled_back_from_id,
        metrics,
    })
}

#[cfg(test)]
#[path = "effect_tests.rs"]
mod tests;
