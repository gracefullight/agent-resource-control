//! `meter.jobs_per_core_hour` (Phase 4 learning-and-foreground contract;
//! MTR-017): completed jobs per CPU core-hour over a range, computed from
//! the Meter readings of completed jobs. Lane C (task-2c) implements the
//! read (`arc_storage::meter_core_hours::read`).
//!
//! Frozen: the window is the `meter.trend` window of the same
//! `{range, end_ms}` (UTC-aligned, `end_ms` rounded up to a bucket).
//! `measured_jobs` are the completed jobs in the window with a CPU reading,
//! `cpu_core_hours` is the sum of their CPU core-seconds / 3600 and
//! `jobs_per_core_hour = measured_jobs / cpu_core_hours`. Zero or unknown
//! core-hours is `null` ("no data"), never infinity or 0.
use super::trend::{TrendQuery, TrendRange};
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CAPABILITY: &str = "meter.jobs_per_core_hour.v1";
pub const OPERATION_JOBS_PER_CORE_HOUR: &str = "meter.jobs_per_core_hour";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_CORE_HOURS_BYTES: usize = 4096;

/// `end_ms` is explicit on every request (Unix milliseconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreHoursQuery {
    pub range: TrendRange,
    pub end_ms: u64,
}

impl CoreHoursQuery {
    /// `(start_ms, end_ms)`: the `meter.trend` window of this range.
    pub fn window(&self) -> Option<(u64, u64)> {
        TrendQuery {
            range: self.range,
            end_ms: self.end_ms,
        }
        .window()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobsPerCoreHour {
    pub schema_version: u32,
    pub query: CoreHoursQuery,
    pub start_ms: u64,
    pub end_ms: u64,
    /// Jobs that completed in the window.
    pub completed_jobs: u64,
    /// Completed jobs in the window with a Meter CPU reading.
    pub measured_jobs: u64,
    pub cpu_core_hours: Option<f64>,
    pub jobs_per_core_hour: Option<f64>,
}

pub fn decode_query(payload: &Value) -> Result<CoreHoursQuery, &'static str> {
    if !payload.is_object() || payload.to_string().len() > 512 {
        return Err(ERROR_INVALID_REQUEST);
    }
    let query = CoreHoursQuery::deserialize(payload).map_err(|_| ERROR_INVALID_REQUEST)?;
    query.window().map(|_| query).ok_or(ERROR_INVALID_REQUEST)
}

/// A reply is valid only for its query: the frozen window, finite
/// non-negative values, and a ratio only where core-hours are positive.
pub fn decode_result(
    value: &Value,
    query: &CoreHoursQuery,
) -> Result<JobsPerCoreHour, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_CORE_HOURS_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = JobsPerCoreHour::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    let finite = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v >= 0.0);
    let ratio = match (reply.cpu_core_hours, reply.jobs_per_core_hour) {
        (Some(hours), Some(ratio)) if hours > 0.0 => {
            let expected = reply.measured_jobs as f64 / hours;
            (ratio - expected).abs() <= expected.abs() * 1e-9
        }
        (Some(hours), None) => hours == 0.0 || reply.measured_jobs == 0,
        (None, None) => true,
        _ => false,
    };
    let valid = reply.schema_version == SCHEMA_VERSION
        && reply.query == *query
        && query.window() == Some((reply.start_ms, reply.end_ms))
        && reply.measured_jobs <= reply.completed_jobs
        && finite(reply.cpu_core_hours)
        && finite(reply.jobs_per_core_hour)
        && ratio;
    valid.then_some(reply).ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn zero_core_hours_is_no_data_and_the_ratio_is_exact() {
        let query = decode_query(&json!({"range": "day", "end_ms": 86_400_000u64})).unwrap();
        assert!(decode_query(&json!({"range": "day"})).is_err());
        let (start_ms, end_ms) = query.window().unwrap();
        let reply = |hours: Option<f64>, ratio: Option<f64>| {
            json!({"schema_version": 1, "query": query, "start_ms": start_ms,
                "end_ms": end_ms, "completed_jobs": 4, "measured_jobs": 3,
                "cpu_core_hours": hours, "jobs_per_core_hour": ratio})
        };
        assert!(decode_result(&reply(Some(1.5), Some(2.0)), &query).is_ok());
        assert!(decode_result(&reply(Some(1.5), Some(2.5)), &query).is_err());
        assert!(decode_result(&reply(Some(0.0), None), &query).is_ok());
        assert!(decode_result(&reply(None, None), &query).is_ok());
        assert!(decode_result(&reply(None, Some(1.0)), &query).is_err());
        assert!(decode_result(&reply(Some(1.5), None), &query).is_err());
    }
}
