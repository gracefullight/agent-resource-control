//! Frozen Phase 4 traffic-polish vocabulary (contract
//! `.arc-verify/phase-4-traffic-polish/contract.md`; TRF-012, TRF-017,
//! TRF-020, TRF-021, NFR-027, `notifications.critical_pressure`).
//!
//! Like the fairness and learning reasons, a [`GateReason`] is additive and
//! negotiated: `DecisionReason` stays the vocabulary of protocol-1 replies,
//! v1 diagnostics, policy replies and the generated desktop bindings, so it
//! gains no variant. A decision reason is stored as the raw
//! `policy_decisions.reason_code` tag; every reader that did not opt in
//! receives [`GateReason::projection`]. The two audit kinds are carried as
//! the `reason` of an `audit_events` payload and never as a job decision.
use crate::{DecisionKind, DecisionReason};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateReason {
    /// TRF-012: a new Build or Test admission waits QUEUED while measured
    /// disk I/O pressure is High. Running jobs continue.
    DiskIoPressure,
    /// TRF-017: the job claims a port, test database or device that a
    /// granted or running job holds; it waits QUEUED until the holder
    /// releases it.
    ResourceConflict,
    /// TRF-020: an identical queued Test or Lint/Typecheck job joined its
    /// running twin; it takes no permit and starts no process.
    Coalesced,
    /// TRF-021: a queued Test or Lint/Typecheck job was cancelled before
    /// it started because a newer job with a different source tree replaced it.
    Superseded,
    /// Audit kind (`resource.pressure.alert`): one deduplicated alert for a
    /// transition to Critical pressure while `notifications.critical_pressure`
    /// is ON. Never a job decision.
    PressureAlert,
    /// Audit kind (`ipc.connection.closed`, NFR-027 item 2): a client
    /// connection that stopped reading replies was closed at its write limit.
    /// Never a job decision.
    StalledConnectionClosed,
}

impl GateReason {
    pub const ALL: [Self; 6] = [
        Self::DiskIoPressure,
        Self::ResourceConflict,
        Self::Coalesced,
        Self::Superseded,
        Self::PressureAlert,
        Self::StalledConnectionClosed,
    ];
    /// The reasons recorded on a job's `policy_decisions` row.
    pub const DECISIONS: [Self; 4] = [
        Self::DiskIoPressure,
        Self::ResourceConflict,
        Self::Coalesced,
        Self::Superseded,
    ];

    /// The valid existing pair a reader without the negotiated read receives.
    /// A hold reads `wait/fifo`; a joined job is a reuse of the twin's run;
    /// a superseded job is `cancel/cancelled`. The audit kinds, if one is
    /// ever read as a decision, read `preserve/running` (running jobs continue).
    pub const fn projection(self) -> (DecisionKind, DecisionReason) {
        match self {
            Self::DiskIoPressure | Self::ResourceConflict => {
                (DecisionKind::Wait, DecisionReason::Fifo)
            }
            Self::Coalesced => (DecisionKind::Reuse, DecisionReason::ExistingReservation),
            Self::Superseded => (DecisionKind::Cancel, DecisionReason::Cancelled),
            Self::PressureAlert | Self::StalledConnectionClosed => {
                (DecisionKind::Preserve, DecisionReason::Running)
            }
        }
    }

    /// The raw stored tag.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DiskIoPressure => "disk_io_pressure",
            Self::ResourceConflict => "resource_conflict",
            Self::Coalesced => "coalesced",
            Self::Superseded => "superseded",
            Self::PressureAlert => "pressure_alert",
            Self::StalledConnectionClosed => "stalled_connection_closed",
        }
    }
}

/// The daemon's classification of the measured host disk I/O rate (TRF-012)
/// against its internal thresholds. `Unknown` (no reading, unsupported or a
/// first sample) never holds a job: an unverifiable claim never blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiskIoLevel {
    #[default]
    Unknown,
    Normal,
    High,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        NegotiatedReason, ObservationAvailability, ObservationSummary, RecordedDecision,
        POLICY_VERSION,
    };
    use serde_json::json;

    #[test]
    fn gate_reasons_are_disjoint_and_project_to_a_valid_existing_decision() {
        for reason in GateReason::ALL {
            let raw = json!(reason);
            assert_eq!(raw, json!(reason.as_str()));
            assert!(serde_json::from_value::<DecisionReason>(raw.clone()).is_err());
            assert!(serde_json::from_value::<crate::FairnessReason>(raw.clone()).is_err());
            assert!(
                serde_json::from_value::<crate::learning::LearningReason>(raw.clone()).is_err()
            );
            let negotiated: NegotiatedReason = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(negotiated, NegotiatedReason::Gate(reason));
            assert_eq!(json!(negotiated), raw);
            let (kind, projected) = reason.projection();
            assert_eq!(negotiated.projected(), projected);
            let decision = RecordedDecision {
                policy_version: POLICY_VERSION.into(),
                kind,
                reason: projected,
                decided_at_ms: 1,
                permit_generation: None,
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
            assert!(decision.is_valid(), "{reason:?}: {decision:?}");
        }
        assert_eq!(DiskIoLevel::default(), DiskIoLevel::Unknown);
    }
}
