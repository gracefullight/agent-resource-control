//! Lane C (task-2c; MTR-017): completed jobs per CPU core-hour from the
//! Meter readings of completed jobs (`meter.jobs_per_core_hour`).
//!
//! A job is *completed* in a window when its process ran to a terminal
//! outcome (`SUCCEEDED`, `FAILED`, `SIGNALED` or the legacy `COMPLETED`)
//! and its recorded `finished_at` lies in `[start_ms, end_ms)`. Spawn
//! failures, unknown outcomes and jobs still running are not completed.
//! REMOTE_CI and REMOTE_EXEC jobs are not metered locally and are excluded.
//!
//! A completed job is *measured* when its stored job Meter report is the
//! `canonical_root` of its own usage and carries a finite, non-negative
//! waited CPU total (`cpu_core_seconds.total`). A job included in another
//! root is completed but never measured, so no CPU is summed twice (the
//! rule of `usage_summary`).
//!
//! `cpu_core_hours` is the measured CPU total / 3600 and
//! `jobs_per_core_hour = measured_jobs / cpu_core_hours`. Without a measured
//! job the core-hours are `null`; zero core-hours make the ratio `null`
//! ("no data"), never infinity or 0.
use crate::jobs::{JobError, JobResult};
use arc_ipc::meter::core_hours::{CoreHoursQuery, JobsPerCoreHour, SCHEMA_VERSION};
use rusqlite::{params, Connection};

const SECONDS_PER_HOUR: f64 = 3600.0;

const TALLY_SQL: &str = "
    SELECT count(*),
        count(CASE WHEN measured THEN 1 END),
        sum(CASE WHEN measured THEN cpu END)
    FROM (
        SELECT coalesce(m.relation='canonical_root' AND m.report_json IS NOT NULL
                AND json_type(m.report_json,'$.cpu_core_seconds.total') IN ('integer','real')
                AND json_extract(m.report_json,'$.cpu_core_seconds.total')>=0,0) AS measured,
            json_extract(m.report_json,'$.cpu_core_seconds.total') AS cpu
        FROM jobs j LEFT JOIN job_meter_summaries m ON m.job_id=j.id
        WHERE j.state IN ('SUCCEEDED','FAILED','SIGNALED','COMPLETED')
          AND j.job_class NOT IN ('REMOTE_CI','REMOTE_EXEC')
          AND typeof(j.finished_at)='integer'
          AND j.finished_at>=?1 AND j.finished_at<?2)";

/// The completed and measured jobs of one window and their CPU total.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tally {
    pub completed_jobs: u64,
    pub measured_jobs: u64,
    pub cpu_core_hours: Option<f64>,
    pub jobs_per_core_hour: Option<f64>,
}

/// Tally `[start_ms, end_ms)`; `None` bounds are open.
pub(crate) fn tally(
    connection: &Connection,
    start_ms: Option<u64>,
    end_ms: Option<u64>,
) -> JobResult<Tally> {
    let bound = |ms: u64| i64::try_from(ms).unwrap_or(i64::MAX);
    let (completed, measured, cpu): (i64, i64, Option<f64>) = connection.query_row(
        TALLY_SQL,
        params![
            start_ms.map_or(i64::MIN, bound),
            end_ms.map_or(i64::MAX, bound)
        ],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let unsigned = |n: i64| u64::try_from(n).map_err(|_| JobError::StorageFailure);
    let (completed_jobs, measured_jobs) = (unsigned(completed)?, unsigned(measured)?);
    let cpu_core_hours = match (measured_jobs, cpu) {
        (0, _) => None,
        (_, Some(seconds)) if seconds.is_finite() && seconds >= 0.0 => {
            Some(seconds / SECONDS_PER_HOUR)
        }
        _ => return Err(JobError::StorageFailure),
    };
    let jobs_per_core_hour = match cpu_core_hours {
        Some(hours) if hours > 0.0 => {
            let ratio = measured_jobs as f64 / hours;
            if !ratio.is_finite() {
                return Err(JobError::StorageFailure);
            }
            Some(ratio)
        }
        _ => None,
    };
    Ok(Tally {
        completed_jobs,
        measured_jobs,
        cpu_core_hours,
        jobs_per_core_hour,
    })
}

pub fn read(connection: &Connection, query: &CoreHoursQuery) -> JobResult<JobsPerCoreHour> {
    let (start_ms, end_ms) = query.window().ok_or(JobError::InvalidRequest)?;
    let tally = tally(connection, Some(start_ms), Some(end_ms))?;
    Ok(JobsPerCoreHour {
        schema_version: SCHEMA_VERSION,
        query: *query,
        start_ms,
        end_ms,
        completed_jobs: tally.completed_jobs,
        measured_jobs: tally.measured_jobs,
        cpu_core_hours: tally.cpu_core_hours,
        jobs_per_core_hour: tally.jobs_per_core_hour,
    })
}

#[cfg(test)]
#[path = "meter_core_hours/tests.rs"]
mod tests;
