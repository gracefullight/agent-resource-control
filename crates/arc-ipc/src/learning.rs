//! Phase 4 self-tuning typed reads (contract, wave 1): the learned cost
//! statistics with per-job `policy.prediction.error` (MET-028; Lane A) and
//! the Adaptive Execution Windows (Lane B). Both are served by the daemon on
//! the single writer and printed by `arcctl policy learning|windows --json`.
//! Requests are `{}` (or `null`). Values that are not known are `null`,
//! never 0. No row holds a path, a command, a vendor or an identity: a
//! signature is `arc_policy::learning::WorkloadSignature::key`.
use crate::ERROR_INVALID_REQUEST;
use arc_policy::learning::{FallbackReason, LearningReason};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[path = "learning/rollback.rs"]
pub mod rollback;

pub const CAPABILITY: &str = "policy.learning.v1";
pub const OPERATION_LEARNING_STATS: &str = "policy.learning_stats";
pub const OPERATION_ADAPTIVE_WINDOWS: &str = "policy.adaptive_windows";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_READ_BYTES: usize = 262_144;
/// Rows per list in one reply (most recently updated first).
pub const MAX_ROWS: usize = 256;

/// The learned statistics of one signature (POL-002, POL-006).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignatureStats {
    pub signature: String,
    pub class: String,
    pub tool_family: String,
    pub project_key: Option<String>,
    pub os_arch: String,
    pub sample_count: u64,
    pub ewma_cpu_core_seconds: Option<f64>,
    pub ewma_peak_rss_bytes: Option<u64>,
    pub ewma_duration_ms: Option<u64>,
    pub p95_peak_rss_bytes: Option<u64>,
    /// Thousandths, 0..=1000.
    pub confidence_permille: u32,
    pub fallback_reason: Option<FallbackReason>,
    pub policy_version: String,
    pub updated_at_ms: u64,
}

/// `policy.prediction.error` of one completed job (MET-028): actual minus
/// predicted, in percent of the prediction and in bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PredictionError {
    pub job_id: String,
    pub signature: String,
    /// `learned` when a learned estimate was applied at admission, else `static`.
    pub basis: String,
    pub predicted_peak_rss_bytes: Option<u64>,
    pub actual_peak_rss_bytes: Option<u64>,
    pub rss_error_bytes: Option<i64>,
    pub rss_error_percent: Option<f64>,
    pub predicted_cpu_core_seconds: Option<f64>,
    pub actual_cpu_core_seconds: Option<f64>,
    pub cpu_error_percent: Option<f64>,
    pub policy_version: String,
    pub recorded_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearningStats {
    pub schema_version: u32,
    /// `learning.enabled` at read time.
    pub learning_enabled: bool,
    pub signatures: Vec<SignatureStats>,
    pub prediction_errors: Vec<PredictionError>,
}

/// One signature's adaptive window (POL-005, TRF-011).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdaptiveWindow {
    pub signature: String,
    pub class: String,
    pub window: u32,
    /// `arc_policy::learning::l0_window_bound` of the frozen Traffic policy.
    pub l0_bound: u32,
    /// The static class window used with `traffic.adaptive` OFF.
    pub static_window: u32,
    pub version: u64,
    pub last_change_at_ms: Option<u64>,
    pub last_reason: Option<LearningReason>,
    pub fallback_reason: Option<FallbackReason>,
    pub recent_failure_rate: Option<f64>,
    pub recent_swap_growth_bytes: Option<i64>,
    pub policy_version: String,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdaptiveWindows {
    pub schema_version: u32,
    pub learning_enabled: bool,
    pub adaptive_enabled: bool,
    pub windows: Vec<AdaptiveWindow>,
}

/// Both reads take `{}` or `null`.
pub fn decode_request(payload: &Value) -> Result<(), &'static str> {
    match payload {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(ERROR_INVALID_REQUEST),
    }
}

fn bounded<T: for<'de> Deserialize<'de>>(value: &Value) -> Result<T, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_READ_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    T::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)
}

pub fn decode_learning_stats(value: &Value) -> Result<LearningStats, &'static str> {
    let reply: LearningStats = bounded(value)?;
    (reply.schema_version == SCHEMA_VERSION
        && reply.signatures.len() <= MAX_ROWS
        && reply.prediction_errors.len() <= MAX_ROWS
        && reply
            .signatures
            .iter()
            .all(|s| s.confidence_permille <= 1000))
    .then_some(reply)
    .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_adaptive_windows(value: &Value) -> Result<AdaptiveWindows, &'static str> {
    let reply: AdaptiveWindows = bounded(value)?;
    // SRS 11.6: a learned window never exceeds its L0 bound or falls below 1.
    (reply.schema_version == SCHEMA_VERSION
        && reply.windows.len() <= MAX_ROWS
        && reply
            .windows
            .iter()
            .all(|w| w.window >= 1 && w.window <= w.l0_bound && w.static_window <= w.l0_bound))
    .then_some(reply)
    .ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn requests_are_empty_and_replies_keep_the_safety_bounds() {
        assert!(decode_request(&Value::Null).is_ok());
        assert!(decode_request(&json!({})).is_ok());
        assert!(decode_request(&json!({"signature": "x"})).is_err());
        let empty = json!({"schema_version": 1, "learning_enabled": true,
            "signatures": [], "prediction_errors": []});
        assert!(decode_learning_stats(&empty).is_ok());
        let window = |window: u32, l0_bound: u32| {
            json!({"schema_version": 1, "learning_enabled": true, "adaptive_enabled": true,
                "windows": [{"signature": "BUILD|GRADLE|-|macos-aarch64", "class": "BUILD",
                "window": window, "l0_bound": l0_bound, "static_window": 1, "version": 1,
                "last_change_at_ms": null, "last_reason": null, "fallback_reason": null,
                "recent_failure_rate": null, "recent_swap_growth_bytes": null,
                "policy_version": "arc-l1-learning-v1", "updated_at_ms": 1}]})
        };
        assert!(decode_adaptive_windows(&window(2, 2)).is_ok());
        assert!(decode_adaptive_windows(&window(3, 2)).is_err());
        assert!(decode_adaptive_windows(&window(0, 2)).is_err());
    }
}
