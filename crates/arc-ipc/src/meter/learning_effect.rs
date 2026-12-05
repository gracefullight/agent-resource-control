//! `meter.learning_effect` (Phase 4 learning-and-foreground contract;
//! POL-013 item 1, MTR-016 item 1). Lane C (task-2c) implements the reads
//! (`arc_storage::learning::{effect, estimate}`) and the desktop view.
//!
//! The reply has two separately typed sections; neither is a
//! [`SavingsReport`](super::savings) and neither claims an improvement:
//! - [`BeforeAfter`]: recorded metrics before and after learning was active,
//!   split at the recorded activation or policy version, each cell with its
//!   sample count; a cell without data is `null`, never 0.
//! - [`SavingsEstimate`]: an estimate derived from the learned statistics
//!   and the recorded admission decisions, compared with the static L0
//!   policy, always labelled `Estimated` and served with its basis (sample
//!   count, confidence, policy version and inputs). Never a measured saving.
//!
//! The request is `{}` or `null`.
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CAPABILITY: &str = "meter.learning_effect.v1";
pub const OPERATION_LEARNING_EFFECT: &str = "meter.learning_effect";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_EFFECT_BYTES: usize = 65_536;

/// What divides "before" from "after".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitKind {
    /// The recorded time learning became active.
    Activation,
    /// The recorded time a learned policy version became active.
    PolicyVersion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitPoint {
    pub kind: SplitKind,
    pub at_ms: u64,
    /// `policy_versions.id` of a `policy_version` split.
    pub policy_version_id: Option<u64>,
}

/// The recorded metrics of POL-013, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectMetric {
    /// Mean absolute `policy.prediction.error`, percent.
    PredictionErrorPercent,
    /// Completed jobs per CPU core-hour (MTR-017 arithmetic).
    JobsPerCoreHour,
    /// Recorded Warning or Critical memory-pressure events.
    PressureEvents,
    /// Recorded swap-growth events.
    SwapEvents,
    /// Mean queue wait of admitted jobs, ms.
    QueueWaitMs,
}

impl EffectMetric {
    pub const ALL: [Self; 5] = [
        Self::PredictionErrorPercent,
        Self::JobsPerCoreHour,
        Self::PressureEvents,
        Self::SwapEvents,
        Self::QueueWaitMs,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectCell {
    pub value: Option<f64>,
    pub sample_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectRow {
    pub metric: EffectMetric,
    pub before: EffectCell,
    pub after: EffectCell,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeforeAfter {
    /// `None` when learning was never recorded as active.
    pub split: Option<SplitPoint>,
    /// `policy_versions.id` of the newest active learned version.
    pub active_policy_version_id: Option<u64>,
    /// Set when the active version was restored by a rollback (POL-012).
    pub rolled_back_from_id: Option<u64>,
    /// One row per [`EffectMetric::ALL`] entry, in that order.
    pub metrics: Vec<EffectRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EstimateLabel {
    Estimated,
}

/// A quantity the learned policy is compared on with the static L0 policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstimateQuantity {
    QueueWaitMs,
    ReservedMemoryBytes,
    ReservedCpuMillis,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EstimatedValue {
    pub quantity: EstimateQuantity,
    pub static_l0: Option<f64>,
    pub learned: Option<f64>,
}

/// The inputs an estimate was derived from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EstimateInputs {
    pub learned_signatures: u64,
    pub recorded_decisions: u64,
    /// The static policy compared against (`arc_policy::L0_PROFILE`).
    pub static_policy: String,
    pub window_start_ms: Option<u64>,
    pub window_end_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavingsEstimate {
    pub label: EstimateLabel,
    pub sample_count: u64,
    /// Thousandths, 0..=1000.
    pub confidence_permille: u32,
    /// The learning policy version string the estimate used.
    pub policy_version: Option<String>,
    pub inputs: EstimateInputs,
    /// Why no estimate is served (for example no learned samples); then
    /// every value is `null`.
    pub unavailable_reason: Option<String>,
    pub values: Vec<EstimatedValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearningEffect {
    pub schema_version: u32,
    pub before_after: BeforeAfter,
    pub savings_estimate: SavingsEstimate,
}

pub fn decode_request(payload: &Value) -> Result<(), &'static str> {
    crate::learning::decode_request(payload)
}

fn finite(value: Option<f64>) -> bool {
    value.is_none_or(f64::is_finite)
}

pub fn decode_result(value: &Value) -> Result<LearningEffect, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_EFFECT_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = LearningEffect::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    let ba = &reply.before_after;
    let metrics: Vec<EffectMetric> = ba.metrics.iter().map(|row| row.metric).collect();
    let estimate = &reply.savings_estimate;
    let valid = reply.schema_version == SCHEMA_VERSION
        && metrics == EffectMetric::ALL
        && ba.metrics.iter().all(|row| {
            [row.before, row.after]
                .iter()
                .all(|cell| finite(cell.value) && (cell.value.is_none() || cell.sample_count > 0))
        })
        && ba
            .split
            .as_ref()
            .is_none_or(|s| (s.kind == SplitKind::PolicyVersion) == s.policy_version_id.is_some())
        && estimate.confidence_permille <= 1000
        && estimate
            .policy_version
            .as_ref()
            .is_none_or(|v| (1..=64).contains(&v.len()))
        && (1..=64).contains(&estimate.inputs.static_policy.len())
        && estimate
            .unavailable_reason
            .as_ref()
            .is_none_or(|r| (1..=64).contains(&r.len()))
        && estimate.values.len() <= 3
        && estimate.values.iter().all(|v| {
            finite(v.static_l0)
                && finite(v.learned)
                && (estimate.unavailable_reason.is_none()
                    || (v.static_l0.is_none() && v.learned.is_none()))
        });
    valid.then_some(reply).ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cell(value: Option<f64>, samples: u64) -> Value {
        json!({"value": value, "sample_count": samples})
    }

    fn reply(estimate_label: &str, before: Value) -> Value {
        let metrics: Vec<Value> = EffectMetric::ALL
            .iter()
            .map(|metric| json!({"metric": metric, "before": before, "after": cell(None, 0)}))
            .collect();
        json!({"schema_version": 1,
            "before_after": {"split": null, "active_policy_version_id": null,
                "rolled_back_from_id": null, "metrics": metrics},
            "savings_estimate": {"label": estimate_label, "sample_count": 0,
                "confidence_permille": 0, "policy_version": null,
                "inputs": {"learned_signatures": 0, "recorded_decisions": 0,
                    "static_policy": "macos-memory-l0-v1", "window_start_ms": null,
                    "window_end_ms": null},
                "unavailable_reason": "no_learned_samples", "values": []}})
    }

    #[test]
    fn the_estimate_is_always_labelled_and_cells_carry_sample_counts() {
        assert!(decode_result(&reply("Estimated", cell(Some(2.0), 3))).is_ok());
        assert!(decode_result(&reply("Measured", cell(None, 0))).is_err());
        // A value never stands without samples, and "no data" is null.
        assert!(decode_result(&reply("Estimated", cell(Some(0.0), 0))).is_err());
        let mut missing = reply("Estimated", cell(None, 0));
        missing["before_after"]["metrics"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert!(decode_result(&missing).is_err());
        let mut measured = reply("Estimated", cell(None, 0));
        measured["savings_estimate"]["measured"] = json!(true);
        assert!(decode_result(&measured).is_err());
    }
}
