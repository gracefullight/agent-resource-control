//! Phase 4 self-tuning storage seam (contract, wave 1; SRS 11, 15.5).
//!
//! - the `learning.enabled` / `traffic.adaptive` switches ([`state`],
//!   compare-and-set on the existing switch route) and the shared [`gate`];
//! - the internal [`tuning`], installed once by the daemon from
//!   `ARC_POLICY_TUNING_FILE` (defaults when unset);
//! - [`signature`]: the `WorkloadSignature` of a recorded job, from its
//!   classification and `jobs.project_key` only;
//! - the admission hook ([`admission`]) and the completion and running-sample
//!   hooks ([`observe`]), whose providers are Lane A's
//!   `crate::learning_stats` and Lane B's `crate::adaptive_windows`;
//! - [`audit`]: the `policy.changed` row of every learned value and window
//!   change (POL-004).
//!
//! With the wave-1 providers every answer is static, so admission, records
//! and replies are exactly those of the static (L0) policy.
pub mod admission;
pub mod observe;
mod switch;

pub(crate) use switch::{read_switch, set_switch};
pub use switch::{state, POLICY_VERSION as SWITCH_POLICY_VERSION};

use crate::jobs::{JobError, JobResult};
use arc_ipc::{governor::GovernorSwitchKey, jobs::JobSnapshot};
use arc_policy::learning::{
    LearnedEvidence, LearningGate, LearningReason, PolicyTuning, WorkloadSignature,
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::json;
use std::sync::OnceLock;

static TUNING: OnceLock<PolicyTuning> = OnceLock::new();

/// Install the daemon's tuning once at startup. `false` when one was
/// already installed (the first one stays).
pub fn install_tuning(tuning: PolicyTuning) -> bool {
    tuning.is_valid() && TUNING.set(tuning).is_ok()
}

/// The installed tuning, or the internal defaults.
pub fn tuning() -> PolicyTuning {
    TUNING.get().copied().unwrap_or_default()
}

/// Both learning switches, read in the caller's transaction.
pub fn gate(connection: &Connection) -> JobResult<LearningGate> {
    Ok(LearningGate {
        learning_enabled: state(connection, GovernorSwitchKey::LearningEnabled)?.enabled,
        adaptive_enabled: state(connection, GovernorSwitchKey::TrafficAdaptive)?.enabled,
    })
}

/// The signature of a recorded job: its classification and the stored
/// `jobs.project_key` digest. `None` for work that is never learned.
pub fn signature(
    connection: &Connection,
    job: &JobSnapshot,
) -> JobResult<Option<WorkloadSignature>> {
    let project: Option<Option<String>> = connection
        .query_row(
            "SELECT project_key FROM jobs WHERE id=?1",
            [job.job_id.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(project) = project else {
        return Err(JobError::InvalidRequest);
    };
    Ok(WorkloadSignature::derive(
        &job.classification,
        project.as_deref(),
    ))
}

/// The audit entity of every learned change.
pub const AUDIT_ENTITY: &str = "policy.learning";
/// The `audit_events.event_type` beside its `policy.changed` row.
pub const AUDIT_EVENT: &str = "POLICY_LEARNED_CHANGED";

/// One `policy.changed` row (and its `POLICY_LEARNED_CHANGED` twin) for a
/// learned value or window change: the reason and the evidence, which holds
/// the before and after values, sample count, estimates, confidence,
/// fallback reason and policy version. Call in the changing transaction.
pub fn audit(
    connection: &Connection,
    reason: LearningReason,
    evidence: &LearnedEvidence,
    now_ms: u64,
) -> JobResult<()> {
    if !evidence.is_valid() {
        return Err(JobError::InvalidRequest);
    }
    crate::policy::change_audit::learned(
        connection,
        AUDIT_EVENT,
        AUDIT_ENTITY,
        &json!({"reason": reason, "evidence": evidence}),
        now_ms,
    )
}

#[cfg(test)]
#[path = "learning/tests.rs"]
mod tests;
