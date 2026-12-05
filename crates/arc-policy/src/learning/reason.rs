//! Frozen Phase 4 reason vocabulary and learned evidence (SRS 11.6, 11.7,
//! POL-004, MTR-013).
//!
//! Like the fairness reasons, a [`LearningReason`] is additive and
//! negotiated: `DecisionReason` stays the vocabulary of protocol-1 replies,
//! v1 diagnostics and policy replies, so it gains no variant. A learning
//! reason is stored as the raw `policy_decisions.reason_code` tag with its
//! [`LearnedEvidence`] in `learned_evidence_json`; every reader that did not
//! opt in receives [`LearningReason::projection`], and the raw tag plus the
//! evidence cross the wire only in `traffic.decision_history`.
use crate::{DecisionKind, DecisionReason};
use arc_core::meter::MemoryPressure;
use arc_traffic::{Policy, TrafficClass};
use serde::{Deserialize, Serialize};

/// The policy version recorded with every learned value and window change.
pub const LEARNING_POLICY_VERSION: &str = "arc-l1-learning-v1";
/// Larger stored evidence documents are refused.
pub const MAX_EVIDENCE_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearningReason {
    /// Admitted with the learned (P95) reservation in place of the static one.
    LearnedEstimate,
    /// Waited because the signature's adaptive window, below its L0 bound
    /// after a shrink, was full.
    WindowShrunk,
    /// Admitted in a slot the adaptive window grew beyond the static window.
    WindowGrown,
    /// A running job's measured RSS exceeded its reservation; the active
    /// reservation was raised to the observed value (TRF-016). Never a signal.
    ReservationRaised,
    /// Admitted under the static L0 policy after an anomaly; the evidence
    /// carries the [`FallbackReason`].
    FallbackL0,
    /// Admitted under the static policy because `learning.enabled` is OFF.
    LearningDisabled,
}

impl LearningReason {
    pub const ALL: [Self; 6] = [
        Self::LearnedEstimate,
        Self::WindowShrunk,
        Self::WindowGrown,
        Self::ReservationRaised,
        Self::FallbackL0,
        Self::LearningDisabled,
    ];

    /// The valid existing pair a reader without the negotiated read receives.
    pub const fn projection(self) -> (DecisionKind, DecisionReason) {
        match self {
            Self::WindowShrunk => (DecisionKind::Wait, DecisionReason::ClassWindow),
            Self::ReservationRaised => (DecisionKind::Preserve, DecisionReason::Running),
            Self::LearnedEstimate
            | Self::WindowGrown
            | Self::FallbackL0
            | Self::LearningDisabled => (DecisionKind::Admit, DecisionReason::Admitted),
        }
    }
}

/// Why new admissions returned to the static L0 policy (SRS 11.7 step 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackReason {
    /// A learned estimate under-predicted a job's RSS and memory pressure
    /// reached Critical (AT-POL-02).
    UnderPredictionCritical,
    /// The recent failure rate regressed against the previous version (POL-007).
    FailureRateRegression,
    /// Swap grew beyond the regression threshold (POL-007).
    SwapGrowthRegression,
    /// A provider proposed a policy that failed static validation; the static
    /// policy was used instead.
    InvalidLearnedPolicy,
}

impl FallbackReason {
    pub const ALL: [Self; 4] = [
        Self::UnderPredictionCritical,
        Self::FailureRateRegression,
        Self::SwapGrowthRegression,
        Self::InvalidLearnedPolicy,
    ];
}

/// The measured evidence of one learned decision or change: before/after
/// values, sample count, estimates, confidence, fallback reason, pressure and
/// policy version. Absent values are `null`, never 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearnedEvidence {
    pub policy_version: String,
    /// `WorkloadSignature::key`.
    pub signature: String,
    pub sample_count: u64,
    /// Confidence in thousandths, 0..=1000.
    pub confidence_permille: u32,
    /// EWMA of peak RSS, bytes.
    pub estimate_memory_bytes: Option<u64>,
    /// P95 of peak RSS from the bounded histogram, bytes.
    pub p95_memory_bytes: Option<u64>,
    /// Learned CPU reservation, millicores.
    pub estimate_cpu_millis: Option<u64>,
    pub reservation_memory_before_bytes: Option<u64>,
    pub reservation_memory_after_bytes: Option<u64>,
    pub reservation_cpu_before_millis: Option<u64>,
    pub reservation_cpu_after_millis: Option<u64>,
    pub window_before: Option<u32>,
    pub window_after: Option<u32>,
    pub fallback_reason: Option<FallbackReason>,
    /// Memory pressure of the observation the decision was made under.
    pub pressure: Option<MemoryPressure>,
}

impl LearnedEvidence {
    /// Evidence with no value yet, for `signature`.
    pub fn new(signature: &str) -> Self {
        Self {
            policy_version: LEARNING_POLICY_VERSION.to_owned(),
            signature: signature.to_owned(),
            sample_count: 0,
            confidence_permille: 0,
            estimate_memory_bytes: None,
            p95_memory_bytes: None,
            estimate_cpu_millis: None,
            reservation_memory_before_bytes: None,
            reservation_memory_after_bytes: None,
            reservation_cpu_before_millis: None,
            reservation_cpu_after_millis: None,
            window_before: None,
            window_after: None,
            fallback_reason: None,
            pressure: None,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.policy_version == LEARNING_POLICY_VERSION
            && !self.signature.is_empty()
            && self.signature.len() <= 256
            && self.confidence_permille <= 1000
            && self.window_before.is_none_or(|w| w >= 1)
            && self.window_after.is_none_or(|w| w >= 1)
    }
}

/// A provider's answer at admission. `Static` keeps the static (L0) value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proposal<T> {
    Static,
    Learned {
        value: T,
        evidence: LearnedEvidence,
    },
    /// Return to the static L0 value; the evidence names the fallback reason.
    Fallback {
        evidence: LearnedEvidence,
    },
}

/// The L0 safe upper bound of a class's adaptive window: the number of that
/// class's static reservations the static budget admits, and never below the
/// static window. A learned window stays within `[1, l0_window_bound]`.
pub fn l0_window_bound(policy: &Policy, class: TrafficClass) -> u32 {
    let limits = policy.class(class);
    let fit = |budget: u64, each: u64| budget.checked_div(each).unwrap_or(0);
    let fits = fit(policy.budget.cpu_millis, limits.reservation.cpu_millis).min(fit(
        policy.budget.memory_bytes,
        limits.reservation.memory_bytes,
    ));
    u32::try_from(fits)
        .unwrap_or(u32::MAX)
        .max(limits.window)
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::POLICY_VERSION;
    use crate::{NegotiatedReason, ObservationAvailability, ObservationSummary, RecordedDecision};
    use serde_json::json;

    #[test]
    fn learning_reasons_are_disjoint_and_project_to_a_valid_existing_decision() {
        for reason in LearningReason::ALL {
            let raw = json!(reason);
            assert!(serde_json::from_value::<DecisionReason>(raw.clone()).is_err());
            let (kind, projected) = reason.projection();
            let decision = RecordedDecision {
                policy_version: POLICY_VERSION.into(),
                kind,
                reason: projected,
                decided_at_ms: 1,
                permit_generation: (kind == DecisionKind::Admit).then_some(1),
                observation: ObservationSummary {
                    availability: ObservationAvailability::Missing,
                    pressure: None,
                    age_ms: None,
                    stale_after_ms: None,
                    sampler: None,
                    sequence: None,
                    observed_at_ms: None,
                    observed_monotonic_ms: None,
                },
            };
            assert!(decision.is_valid(), "{decision:?}");
            let negotiated: NegotiatedReason = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(negotiated, NegotiatedReason::Learning(reason));
            assert_eq!(json!(negotiated), raw);
            assert_eq!(negotiated.projected(), projected);
        }
        let tags: Vec<_> = FallbackReason::ALL.iter().map(|r| json!(r)).collect();
        assert_eq!(
            tags,
            [
                json!("under_prediction_critical"),
                json!("failure_rate_regression"),
                json!("swap_growth_regression"),
                json!("invalid_learned_policy"),
            ]
        );
    }

    #[test]
    fn evidence_round_trips_with_nulls_and_is_bounded() {
        let evidence = LearnedEvidence::new("BUILD|CARGO|-|macos-aarch64");
        assert!(evidence.is_valid());
        let value = json!(evidence);
        assert!(value["estimate_memory_bytes"].is_null());
        let back: LearnedEvidence = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(back, evidence);
        assert!(value.to_string().len() <= MAX_EVIDENCE_BYTES);
        let mut extra = value;
        extra["vendor"] = json!("codex");
        assert!(serde_json::from_value::<LearnedEvidence>(extra).is_err());
    }

    #[test]
    fn the_l0_bound_is_the_static_budget_fit_and_never_below_the_static_window() {
        let policy = Policy::default();
        assert_eq!(l0_window_bound(&policy, TrafficClass::Build), 1);
        assert_eq!(l0_window_bound(&policy, TrafficClass::Test), 2);
        let mut wide = policy;
        wide.budget.cpu_millis = 4000;
        assert_eq!(l0_window_bound(&wide, TrafficClass::Build), 2);
    }
}
