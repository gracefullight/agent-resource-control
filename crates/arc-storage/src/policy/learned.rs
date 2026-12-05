//! Learned decisions on the existing `policy_decisions` rows (Phase 4
//! contract, wave 1; POL-004, MTR-013).
//!
//! A learned decision is recorded like a fairness reason: the raw
//! `LearningReason` tag in `reason_code` (projected for every v1 reader by
//! `NegotiatedReason::projected`), or an existing reason, with the measured
//! `LearnedEvidence` in `learned_evidence_json`. Validation, retention and
//! transition de-duplication are those of `policy::record`.
use super::{insert, record_effective, retention, tag, E};
use crate::jobs::JobResult;
use arc_ipc::jobs::JobId;
use arc_policy::{
    learning::{LearnedEvidence, LearningReason, MAX_EVIDENCE_BYTES},
    DecisionKind, EffectivePolicy, NegotiatedReason, RecordedDecision, POLICY_STATE_KEY,
    POLICY_VERSION,
};
use rusqlite::{Connection, OptionalExtension};

/// A fair turn has its own displayed reason. Keep the grant's learning
/// attribution in storage beside the public evidence without changing IPC.
pub(super) fn encode_fair_evidence(
    (source, evidence): (LearningReason, &LearnedEvidence),
) -> JobResult<String> {
    if source.projection().0 != DecisionKind::Admit || !evidence.is_valid() {
        return Err(E::InvalidRequest);
    }
    #[derive(serde::Serialize)]
    struct FairEvidence<'a> {
        admission_learning_reason: LearningReason,
        #[serde(flatten)]
        evidence: &'a LearnedEvidence,
    }
    serde_json::to_string(&FairEvidence {
        admission_learning_reason: source,
        evidence,
    })
    .map_err(|_| E::StorageFailure)
}

/// The public evidence document, without storage-only grant attribution.
pub(crate) fn parse_evidence(raw: Option<String>) -> JobResult<Option<LearnedEvidence>> {
    raw.map(|json| {
        let mut value: serde_json::Value =
            serde_json::from_str(&json).map_err(|_| E::StorageFailure)?;
        if let Some(object) = value.as_object_mut() {
            object.remove("admission_learning_reason");
            object.remove("admission_cpu_core_seconds");
        }
        let evidence: LearnedEvidence =
            serde_json::from_value(value).map_err(|_| E::StorageFailure)?;
        evidence
            .is_valid()
            .then_some(evidence)
            .ok_or(E::StorageFailure)
    })
    .transpose()
}

/// Record one decision of `job_id` with an optional learned reason and its
/// evidence. Call inside the transaction that made the decision. A learning
/// reason must be recorded with the kind of its projection.
#[allow(clippy::too_many_arguments)]
pub fn record(
    connection: &Connection,
    job_id: &JobId,
    policy: &EffectivePolicy,
    kind: DecisionKind,
    reason: NegotiatedReason,
    evidence: Option<&LearnedEvidence>,
    generation: Option<u64>,
    now: u64,
) -> JobResult<()> {
    let projected = reason.projected();
    let record = RecordedDecision {
        policy_version: POLICY_VERSION.into(),
        kind,
        reason: projected,
        decided_at_ms: now,
        permit_generation: generation,
        observation: policy.observation.clone(),
    };
    let consistent = match reason {
        NegotiatedReason::Learning(learning) => learning.projection() == (kind, projected),
        // Phase 4 traffic polish: only the four decision reasons, each with
        // the kind of its projection; the audit kinds are never decisions.
        NegotiatedReason::Gate(gate) => {
            arc_policy::traffic_gate::GateReason::DECISIONS.contains(&gate)
                && gate.projection() == (kind, projected)
        }
        NegotiatedReason::Fairness(_) => false,
        NegotiatedReason::Recorded(_) => true,
    };
    if !consistent || !record.is_valid() || evidence.is_some_and(|e| !e.is_valid()) {
        return Err(E::InvalidRequest);
    }
    let evidence = evidence
        .map(|e| serde_json::to_string(e).map_err(|_| E::StorageFailure))
        .transpose()?;
    if evidence
        .as_ref()
        .is_some_and(|e| e.len() > MAX_EVIDENCE_BYTES)
    {
        return Err(E::InvalidRequest);
    }
    record_effective(connection, policy, now)?;
    if retention::job_expired(connection, job_id, now)? {
        return Ok(());
    }
    insert(
        connection,
        Some(job_id),
        policy,
        &tag(&kind)?,
        &tag(&reason)?,
        generation,
        now,
        evidence.as_deref(),
    )
}

/// The last recorded effective policy, for a decision made outside an
/// admission transaction (a running-job reservation raise, TRF-016).
pub fn last_effective(connection: &Connection) -> JobResult<Option<EffectivePolicy>> {
    let state: Option<Option<String>> = connection
        .query_row(
            "SELECT state_json FROM policy_states WHERE key=?1",
            [POLICY_STATE_KEY],
            |row| row.get(0),
        )
        .optional()?;
    state
        .flatten()
        .map(|json| {
            let policy: EffectivePolicy =
                serde_json::from_str(&json).map_err(|_| E::StorageFailure)?;
            policy.is_valid().then_some(policy).ok_or(E::StorageFailure)
        })
        .transpose()
}
