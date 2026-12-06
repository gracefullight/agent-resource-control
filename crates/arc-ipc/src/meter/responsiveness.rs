//! Proxy interactive responsiveness (Phase 4 closeout contract; MET-029
//! item 1, G-04 item 1): `interactive.response.latency_ms`.
//!
//! `arcctl bench responsiveness --runs N -- <workload>` runs a foreground
//! probe that requests a wake every fixed internal interval and performs a
//! fixed small unit of work; each sample is the delay from the requested to
//! the actual completion, in milliseconds (monotonic clock). The probe sends
//! one [`RecordBatch`] per arm to [`OPERATION_RECORD`]; the daemon stores
//! the samples (`responsiveness_samples`, migration 0021) and writes one
//! `meter.responsiveness.arm` audit row for the arm's [`ArmSummary`].
//! [`OPERATION_READ`] answers the stored sample count, P50 and P95 of one
//! run and arm (`arcctl metrics responsiveness --json`).
//!
//! A daemon holding [`ADVERTISEMENT`] beside its socket serves both
//! operations; a client that finds it missing reports the daemon as not
//! supporting [`CAPABILITY`] and asks for an update and restart. Every
//! value is a proxy measurement reported as measured, never a claim.
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CAPABILITY: &str = "meter.responsiveness.v1";
pub const ADVERTISEMENT: &str = ".meter-responsiveness-v1";
pub const OPERATION_RECORD: &str = "meter.responsiveness.record";
pub const OPERATION_READ: &str = "meter.responsiveness";
pub const METRIC: &str = "interactive.response.latency_ms";
pub const SCHEMA_VERSION: u32 = 1;
/// At most this many samples in one batch (one arm).
pub const MAX_BATCH_SAMPLES: usize = 2048;
pub const MAX_RECORD_BYTES: usize = 256 * 1024;
pub const MAX_READ_BYTES: usize = 4096;
pub const MAX_RUN_ID_LEN: usize = 64;
/// The largest sample index the table accepts.
pub const MAX_SAMPLE_INDEX: u32 = 1_048_575;
/// At most this many workload runs per arm.
pub const MAX_RUNS: u32 = 1000;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// The bench arm: `off` runs the workload directly, `on` through `arcctl exec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arm {
    Off,
    On,
}

impl Arm {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
        }
    }
}

/// One completed wake of the probe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LatencySample {
    pub index: u32,
    pub requested_at_ms: u64,
    pub completed_at_ms: u64,
    /// Finite and non-negative.
    pub latency_ms: f64,
}

impl LatencySample {
    pub fn is_valid(&self) -> bool {
        self.index <= MAX_SAMPLE_INDEX
            && self.requested_at_ms <= MAX_SAFE_INTEGER
            && self.completed_at_ms <= MAX_SAFE_INTEGER
            && self.latency_ms.is_finite()
            && self.latency_ms >= 0.0
            && self.latency_ms <= MAX_SAFE_INTEGER as f64
    }
}

/// One arm's workload outcome, measured the same way in both arms (child
/// rusage); failures are counted, never dropped (SRS 18.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmSummary {
    pub runs: u32,
    pub completed: u32,
    /// One entry per run, in run order; `None` when a run ended by signal.
    pub exit_codes: Vec<Option<i32>>,
    pub wall_ms: u64,
    pub cpu_core_seconds: f64,
    pub peak_rss_bytes: Option<u64>,
}

impl ArmSummary {
    pub fn is_valid(&self) -> bool {
        (1..=MAX_RUNS).contains(&self.runs)
            && self.completed <= self.runs
            && self.exit_codes.len() == self.runs as usize
            && self.wall_ms <= MAX_SAFE_INTEGER
            && self.cpu_core_seconds.is_finite()
            && self.cpu_core_seconds >= 0.0
            && self.peak_rss_bytes.is_none_or(|b| b <= MAX_SAFE_INTEGER)
    }
}

/// [`OPERATION_RECORD`]: one arm's samples and outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordBatch {
    pub run_id: String,
    pub arm: Arm,
    pub samples: Vec<LatencySample>,
    pub summary: ArmSummary,
}

impl RecordBatch {
    pub fn is_valid(&self) -> bool {
        valid_run_id(&self.run_id)
            && self.samples.len() <= MAX_BATCH_SAMPLES
            && self.samples.iter().all(LatencySample::is_valid)
            && self.samples.windows(2).all(|p| p[0].index < p[1].index)
            && self.summary.is_valid()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordResult {
    pub schema_version: u32,
    pub run_id: String,
    pub arm: Arm,
    pub recorded: u32,
}

/// [`OPERATION_READ`]: one run and arm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResponsivenessQuery {
    pub run_id: String,
    pub arm: Arm,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResponsivenessSummary {
    pub schema_version: u32,
    /// Always [`METRIC`].
    pub metric: String,
    pub run_id: String,
    pub arm: Arm,
    pub sample_count: u32,
    /// `None` only when `sample_count` is zero.
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
}

impl ResponsivenessSummary {
    pub fn is_valid_for(&self, query: &ResponsivenessQuery) -> bool {
        let finite = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v >= 0.0);
        self.schema_version == SCHEMA_VERSION
            && self.metric == METRIC
            && self.run_id == query.run_id
            && self.arm == query.arm
            && finite(self.p50_ms)
            && finite(self.p95_ms)
            && (self.sample_count == 0) == self.p50_ms.is_none()
            && self.p50_ms.is_none() == self.p95_ms.is_none()
    }
}

/// Lowercase ASCII letters, digits and `-`, 1 to [`MAX_RUN_ID_LEN`] bytes.
pub fn valid_run_id(id: &str) -> bool {
    (1..=MAX_RUN_ID_LEN).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-')
}

pub fn decode_record(payload: &Value) -> Result<RecordBatch, &'static str> {
    if payload.to_string().len() > MAX_RECORD_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let batch = RecordBatch::deserialize(payload).map_err(|_| ERROR_INVALID_REQUEST)?;
    batch
        .is_valid()
        .then_some(batch)
        .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_record_result(
    value: &Value,
    batch: &RecordBatch,
) -> Result<RecordResult, &'static str> {
    let reply = RecordResult::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    (reply.schema_version == SCHEMA_VERSION
        && reply.run_id == batch.run_id
        && reply.arm == batch.arm
        && reply.recorded as usize == batch.samples.len())
    .then_some(reply)
    .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_query(payload: &Value) -> Result<ResponsivenessQuery, &'static str> {
    let query = ResponsivenessQuery::deserialize(payload).map_err(|_| ERROR_INVALID_REQUEST)?;
    valid_run_id(&query.run_id)
        .then_some(query)
        .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_summary(
    value: &Value,
    query: &ResponsivenessQuery,
) -> Result<ResponsivenessSummary, &'static str> {
    if value.to_string().len() > MAX_READ_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = ResponsivenessSummary::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    reply
        .is_valid_for(query)
        .then_some(reply)
        .ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn summary() -> Value {
        json!({"runs": 2, "completed": 1, "exit_codes": [0, 3], "wall_ms": 40,
               "cpu_core_seconds": 0.5, "peak_rss_bytes": 1024})
    }

    #[test]
    fn a_record_batch_is_bounded_ordered_and_finite() {
        let sample = |index: u32, latency: f64| {
            json!({"index": index, "requested_at_ms": 10, "completed_at_ms": 9,
                   "latency_ms": latency})
        };
        let batch = json!({"run_id": "r-1", "arm": "off",
                           "samples": [sample(0, 0.0), sample(1, 2.5)], "summary": summary()});
        let decoded = decode_record(&batch).unwrap();
        assert_eq!((decoded.arm, decoded.samples.len()), (Arm::Off, 2));
        let reply = json!({"schema_version": 1, "run_id": "r-1", "arm": "off", "recorded": 2});
        assert_eq!(decode_record_result(&reply, &decoded).unwrap().recorded, 2);
        let short = json!({"schema_version": 1, "run_id": "r-1", "arm": "off", "recorded": 1});
        assert!(decode_record_result(&short, &decoded).is_err());
        let mut bad = batch.clone();
        bad["samples"] = json!([sample(1, 1.0), sample(0, 1.0)]);
        assert!(decode_record(&bad).is_err());
        bad["samples"] = json!([sample(0, -1.0)]);
        assert!(decode_record(&bad).is_err());
        bad = batch.clone();
        bad["run_id"] = json!("Run 1");
        assert!(decode_record(&bad).is_err());
        bad = batch.clone();
        bad["summary"]["exit_codes"] = json!([0]);
        assert!(decode_record(&bad).is_err());
        bad = batch;
        bad["arm"] = json!("maybe");
        assert!(decode_record(&bad).is_err());
    }

    #[test]
    fn a_summary_matches_its_query_and_is_empty_only_without_samples() {
        let query = decode_query(&json!({"run_id": "r-1", "arm": "on"})).unwrap();
        let reply = json!({"schema_version": 1, "metric": METRIC, "run_id": "r-1",
                           "arm": "on", "sample_count": 3, "p50_ms": 1.0, "p95_ms": 4.0});
        assert_eq!(decode_summary(&reply, &query).unwrap().sample_count, 3);
        let empty = json!({"schema_version": 1, "metric": METRIC, "run_id": "r-1",
                           "arm": "on", "sample_count": 0, "p50_ms": null, "p95_ms": null});
        assert!(decode_summary(&empty, &query).is_ok());
        let mut wrong = reply.clone();
        wrong["arm"] = json!("off");
        assert!(decode_summary(&wrong, &query).is_err());
        wrong = reply;
        wrong["p95_ms"] = json!(null);
        assert!(decode_summary(&wrong, &query).is_err());
        assert!(decode_query(&json!({"run_id": "", "arm": "on"})).is_err());
    }
}
