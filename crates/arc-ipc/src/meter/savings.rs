//! Wire shapes and validation for explicitly recorded comparison observations.
use serde::{Deserialize, Serialize};

pub const CAPABILITY: &str = "meter.savings.v1";
pub const ADVERTISEMENT: &str = ".meter-savings-v1";
pub const OPERATION_RECORD: &str = "meter.savings.record";
pub const OPERATION_COMPARE: &str = "meter.savings.compare";
pub const OPERATION_LATEST: &str = "meter.savings.latest";
pub const MODEL_BASIS: &str = "monotonic_spawn_to_exit_wall_time";
pub const MAX_BYTES: usize = 4096;
pub const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationMode {
    Off,
    On,
}

/// Hashes identify the workload and declared measurement scope, not raw argv,
/// environment or paths. `workload_revision` digests the executable, its
/// script interpreter and regular-file operands, read identically before spawn
/// and after exit; `None` means that revision evidence could not be
/// established, so the observation is never comparable. Wall timestamps locate
/// the observation; elapsed is measured by one monotonic observer around one
/// explicit child execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComparisonObservation {
    pub id: String,
    pub mode: ObservationMode,
    pub workload_digest: String,
    #[serde(deserialize_with = "required_option")]
    pub workload_revision: Option<String>,
    pub scope_digest: String,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
    pub elapsed_ns: u64,
    pub outcome: super::job::TerminalOutcome,
    pub basis: String,
    /// ARC-on is bound to a recorded terminal managed job; off has no job.
    #[serde(deserialize_with = "required_option")]
    pub managed_job_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComparisonRequest {
    pub baseline_id: String,
    pub observation_id: String,
}

/// Signed values preserve an unfavorable result. The estimate is a model of
/// the two recorded observations, not a measured causal benefit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "availability", rename_all = "snake_case", deny_unknown_fields)]
pub enum PerformanceEstimate {
    Available {
        label: String,
        baseline: Box<ComparisonObservation>,
        observation: Box<ComparisonObservation>,
        saved_ns: i64,
        saved_percent: f64,
        model_basis: String,
    },
    Unavailable {
        reason: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReclaimAvailability {
    Complete,
    Partial,
    Unavailable,
}

/// The measured component is a separate sum of recorded GC reclaim events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavingsReport {
    pub estimate: PerformanceEstimate,
    #[serde(deserialize_with = "required_option")]
    pub reclaimed_bytes: Option<u64>,
    #[serde(deserialize_with = "required_option")]
    pub reclaimed_label: Option<String>,
    pub reclaimed_availability: ReclaimAvailability,
    #[serde(deserialize_with = "required_option")]
    pub reclaimed_reason: Option<String>,
    pub reclaimed_measured_operations: u64,
    pub reclaimed_eligible_operations: u64,
    pub reclaimed_from_ms: u64,
    pub reclaimed_to_ms: u64,
}

fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl ComparisonObservation {
    pub fn is_valid(&self) -> bool {
        hex(&self.id, 32)
            && hex(&self.workload_digest, 64)
            && self
                .workload_revision
                .as_deref()
                .is_none_or(|revision| hex(revision, 64))
            && hex(&self.scope_digest, 64)
            && self.started_at_ms <= self.finished_at_ms
            && self.finished_at_ms <= MAX_SAFE_INTEGER
            && (1..=MAX_SAFE_INTEGER).contains(&self.elapsed_ns)
            && self.basis == MODEL_BASIS
            && match (&self.mode, &self.managed_job_id) {
                (ObservationMode::Off, None) => true,
                (ObservationMode::On, Some(id)) => hex(id, 32),
                _ => false,
            }
            && match self.outcome {
                super::job::TerminalOutcome::Exited { .. } => true,
                super::job::TerminalOutcome::Signaled { signal, .. } => (1..=127).contains(&signal),
            }
    }
}

impl ComparisonRequest {
    pub fn is_valid(&self) -> bool {
        hex(&self.baseline_id, 32) && hex(&self.observation_id, 32)
    }
}

pub fn estimate(
    baseline: &ComparisonObservation,
    observation: &ComparisonObservation,
) -> PerformanceEstimate {
    if !baseline.is_valid() || !observation.is_valid() {
        return PerformanceEstimate::Unavailable {
            reason: "invalid_observation".into(),
        };
    }
    if baseline.mode != ObservationMode::Off || observation.mode != ObservationMode::On {
        return PerformanceEstimate::Unavailable {
            reason: "mode_mismatch".into(),
        };
    }
    if baseline.workload_digest != observation.workload_digest {
        return PerformanceEstimate::Unavailable {
            reason: "workload_mismatch".into(),
        };
    }
    match (&baseline.workload_revision, &observation.workload_revision) {
        (Some(a), Some(b)) if a == b => (),
        (Some(_), Some(_)) => {
            return PerformanceEstimate::Unavailable {
                reason: "workload_revision_mismatch".into(),
            }
        }
        _ => {
            return PerformanceEstimate::Unavailable {
                reason: "workload_revision_unverified".into(),
            }
        }
    }
    if baseline.scope_digest != observation.scope_digest {
        return PerformanceEstimate::Unavailable {
            reason: "scope_mismatch".into(),
        };
    }
    if baseline.basis != observation.basis || baseline.outcome != observation.outcome {
        return PerformanceEstimate::Unavailable {
            reason: "outcome_or_basis_mismatch".into(),
        };
    }
    let saved_ns = baseline.elapsed_ns as i64 - observation.elapsed_ns as i64;
    PerformanceEstimate::Available {
        label: "Estimated".into(),
        baseline: Box::new(baseline.clone()),
        observation: Box::new(observation.clone()),
        saved_ns,
        saved_percent: 100.0 * saved_ns as f64 / baseline.elapsed_ns as f64,
        model_basis: MODEL_BASIS.into(),
    }
}

fn object_tree(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Array(_) => false,
        serde_json::Value::Object(map) => map.values().all(object_tree),
        _ => true,
    }
}

fn decode<T: serde::de::DeserializeOwned>(value: &serde_json::Value) -> Result<T, &'static str> {
    if !value.is_object()
        || !object_tree(value)
        || serde_json::to_vec(value).map_or(true, |b| b.len() > MAX_BYTES)
    {
        return Err(crate::ERROR_INVALID_REQUEST);
    }
    serde_json::from_value(value.clone()).map_err(|_| crate::ERROR_INVALID_REQUEST)
}

pub fn decode_observation(
    value: &serde_json::Value,
) -> Result<ComparisonObservation, &'static str> {
    let observation: ComparisonObservation = decode(value)?;
    observation
        .is_valid()
        .then_some(observation)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

pub fn decode_comparison(value: &serde_json::Value) -> Result<ComparisonRequest, &'static str> {
    let query: ComparisonRequest = decode(value)?;
    query
        .is_valid()
        .then_some(query)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

pub fn decode_report(value: &serde_json::Value) -> Result<SavingsReport, &'static str> {
    let report: SavingsReport = decode(value)?;
    let valid_estimate = match &report.estimate {
        PerformanceEstimate::Available {
            label,
            baseline,
            observation,
            saved_ns,
            saved_percent,
            model_basis,
        } => {
            matches!(estimate(baseline, observation), PerformanceEstimate::Available { saved_ns: expected_ns, saved_percent: expected_percent, .. }
                if expected_ns == *saved_ns && saved_percent.is_finite() && (expected_percent - *saved_percent).abs() <= 1e-9_f64.max(expected_percent.abs() * f64::EPSILON * 4.0))
                && model_basis == MODEL_BASIS
                && label == "Estimated"
        }
        PerformanceEstimate::Unavailable { reason } => matches!(
            reason.as_str(),
            "missing_baseline"
                | "missing_observation"
                | "invalid_observation"
                | "mode_mismatch"
                | "workload_mismatch"
                | "workload_revision_mismatch"
                | "workload_revision_unverified"
                | "scope_mismatch"
                | "outcome_or_basis_mismatch"
        ),
    };
    let valid_reclaim = report.reclaimed_from_ms <= report.reclaimed_to_ms
        && report.reclaimed_to_ms <= MAX_SAFE_INTEGER
        && report.reclaimed_eligible_operations <= MAX_SAFE_INTEGER
        && report.reclaimed_measured_operations <= report.reclaimed_eligible_operations
        && report.reclaimed_bytes.is_none_or(|v| v <= MAX_SAFE_INTEGER)
        && match report.reclaimed_availability {
            ReclaimAvailability::Complete => {
                report.reclaimed_bytes.is_some()
                    && report.reclaimed_label.as_deref() == Some("Measured")
                    && report.reclaimed_measured_operations > 0
                    && report.reclaimed_measured_operations == report.reclaimed_eligible_operations
                    && report.reclaimed_reason.is_none()
            }
            ReclaimAvailability::Partial => {
                report.reclaimed_bytes.is_some()
                    && report.reclaimed_label.as_deref() == Some("Measured")
                    && report.reclaimed_measured_operations > 0
                    && report.reclaimed_measured_operations <= report.reclaimed_eligible_operations
                    && report.reclaimed_reason.as_deref() == Some("incomplete_records")
            }
            ReclaimAvailability::Unavailable => {
                report.reclaimed_bytes.is_none()
                    && report.reclaimed_label.is_none()
                    && report.reclaimed_measured_operations == 0
                    && report.reclaimed_reason.as_deref() == Some("no_recorded_reclaim")
            }
        };
    (valid_estimate && valid_reclaim)
        .then_some(report)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn observation(mode: ObservationMode, elapsed_ns: u64) -> ComparisonObservation {
        ComparisonObservation {
            id: if mode == ObservationMode::Off {
                "a".repeat(32)
            } else {
                "b".repeat(32)
            },
            mode,
            workload_digest: "c".repeat(64),
            workload_revision: Some("9".repeat(64)),
            scope_digest: "d".repeat(64),
            started_at_ms: 1,
            finished_at_ms: 2,
            elapsed_ns,
            outcome: super::super::TerminalOutcome::Exited { code: 0 },
            basis: MODEL_BASIS.into(),
            managed_job_id: (mode == ObservationMode::On).then(|| "e".repeat(32)),
        }
    }
    #[test]
    fn validates_signed_estimates_and_rejects_untrusted_evidence() {
        let off = observation(ObservationMode::Off, 20);
        let mut on = observation(ObservationMode::On, 30);
        assert!(matches!(
            estimate(&off, &on),
            PerformanceEstimate::Available {
                saved_ns: -10,
                saved_percent: -50.0,
                ..
            }
        ));
        on.workload_digest = "f".repeat(64);
        assert!(
            matches!(estimate(&off, &on), PerformanceEstimate::Unavailable { reason } if reason == "workload_mismatch")
        );
        on.workload_digest = off.workload_digest.clone();
        on.workload_revision = Some("8".repeat(64));
        assert!(
            matches!(estimate(&off, &on), PerformanceEstimate::Unavailable { reason } if reason == "workload_revision_mismatch")
        );
        on.workload_revision = None;
        assert!(on.is_valid());
        assert!(
            matches!(estimate(&off, &on), PerformanceEstimate::Unavailable { reason } if reason == "workload_revision_unverified")
        );
        on.workload_revision = off.workload_revision.clone();
        on.outcome = super::super::TerminalOutcome::Exited { code: 17 };
        assert!(
            matches!(estimate(&off, &on), PerformanceEstimate::Unavailable { reason } if reason == "outcome_or_basis_mismatch")
        );
        let mut malformed = serde_json::to_value(off).unwrap();
        malformed["workload_revision"] = serde_json::json!("not-a-digest");
        assert!(decode_observation(&malformed).is_err());
        malformed
            .as_object_mut()
            .unwrap()
            .remove("workload_revision");
        assert!(decode_observation(&malformed).is_err());
        malformed["workload_revision"] = serde_json::Value::Null;
        assert!(decode_observation(&malformed).is_ok());
        malformed["elapsed_ns"] = serde_json::json!(MAX_SAFE_INTEGER + 1);
        assert!(decode_observation(&malformed).is_err());
        malformed["elapsed_ns"] = serde_json::json!(1);
        malformed["outcome"] =
            serde_json::json!({"kind":"SIGNALED","signal":0,"core_dumped":false});
        assert!(decode_observation(&malformed).is_err());
        assert!(decode_observation(&serde_json::json!([])).is_err());
        assert!(decode_comparison(
            &serde_json::json!({"baseline_id":"private","observation_id":"x"})
        )
        .is_err());
    }
}
