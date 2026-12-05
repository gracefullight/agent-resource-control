//! `policy.rollback` (Phase 4 learning-and-foreground contract; POL-012
//! item 2): restore the previous learned policy version, not the static L0
//! policy. Lane B (task-2b) implements the storage side
//! (`arc_storage::learning::versions::rollback`).
//!
//! A compare-and-set: `expected_version` is the `policy_versions.id` of the
//! newest active learned version (0 when none is recorded). The daemon
//! rolls back only when it is still that version, writing exactly one
//! `policy.changed` audit row with reason `policy_rolled_back`.
//!
//! Negotiation: a daemon that does not serve this operation answers
//! `UNSUPPORTED_CAPABILITY`, which clients report as [`ERROR_UNSUPPORTED`]
//! with [`UNSUPPORTED_MESSAGE`]; a client never retries another operation.
use crate::{jobs::MAX_TIMESTAMP, ERROR_INVALID_REQUEST};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CAPABILITY: &str = "policy.rollback.v1";
pub const OPERATION_POLICY_ROLLBACK: &str = "policy.rollback";
pub const ERROR_UNSUPPORTED: &str = "POLICY_ROLLBACK_UNSUPPORTED";
pub const UNSUPPORTED_MESSAGE: &str = "POLICY_ROLLBACK_UNSUPPORTED: this daemon does not support policy rollback; nothing was changed. Update ARC and restart the daemon";
pub const MAX_ROLLBACK_BYTES: usize = 4096;
/// The actionable refusal of [`RollbackResult::LearningDisabled`].
pub const LEARNING_DISABLED_MESSAGE: &str = "POLICY_ROLLBACK_LEARNING_DISABLED: learning.enabled is OFF; turn it ON to roll back a learned policy version (arcctl switch set learning.enabled on). Nothing was changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollbackRequest {
    pub expected_version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "SCREAMING_SNAKE_CASE",
    deny_unknown_fields
)]
pub enum RollbackResult {
    /// The previous learned version is active again.
    RolledBack {
        from_version: u64,
        to_version: u64,
        /// The learning policy version string of the restored version.
        policy_version: String,
        rolled_back_at_ms: u64,
    },
    /// The newest active version is not the expected one; nothing changed.
    Conflict { current_version: u64 },
    /// The expected version has no previous learned version; nothing changed.
    NoPreviousVersion { current_version: u64 },
    /// `learning.enabled` is OFF: every learned update is frozen, so the
    /// rollback is refused before any write; nothing changed.
    LearningDisabled { current_version: u64 },
}

pub fn decode_request(payload: &Value) -> Result<RollbackRequest, &'static str> {
    if !payload.is_object() || payload.to_string().len() > 256 {
        return Err(ERROR_INVALID_REQUEST);
    }
    let request = RollbackRequest::deserialize(payload).map_err(|_| ERROR_INVALID_REQUEST)?;
    (request.expected_version <= MAX_TIMESTAMP)
        .then_some(request)
        .ok_or(ERROR_INVALID_REQUEST)
}

/// A reply is valid only for its request.
pub fn decode_result(
    value: &Value,
    request: &RollbackRequest,
) -> Result<RollbackResult, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_ROLLBACK_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = RollbackResult::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    let valid = match &reply {
        RollbackResult::RolledBack {
            from_version,
            to_version,
            policy_version,
            rolled_back_at_ms,
        } => {
            *from_version == request.expected_version
                && (1..*from_version).contains(to_version)
                && (1..=64).contains(&policy_version.len())
                && *rolled_back_at_ms <= MAX_TIMESTAMP
        }
        RollbackResult::Conflict { current_version } => {
            *current_version != request.expected_version && *current_version <= MAX_TIMESTAMP
        }
        RollbackResult::NoPreviousVersion { current_version } => {
            *current_version == request.expected_version
        }
        RollbackResult::LearningDisabled { current_version } => *current_version <= MAX_TIMESTAMP,
    };
    valid.then_some(reply).ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rollback_is_a_compare_and_set_and_replies_must_match_the_request() {
        let request = decode_request(&json!({"expected_version": 3})).unwrap();
        assert!(decode_request(&json!({"expected_version": 3, "x": 1})).is_err());
        assert!(decode_request(&json!({})).is_err());
        let ok = json!({"status": "ROLLED_BACK", "from_version": 3, "to_version": 2,
            "policy_version": "arc-l1-learning-v1", "rolled_back_at_ms": 5});
        assert!(decode_result(&ok, &request).is_ok());
        let forward = json!({"status": "ROLLED_BACK", "from_version": 3, "to_version": 4,
            "policy_version": "arc-l1-learning-v1", "rolled_back_at_ms": 5});
        assert!(decode_result(&forward, &request).is_err());
        assert!(decode_result(
            &json!({"status": "CONFLICT", "current_version": 4}),
            &request
        )
        .is_ok());
        assert!(decode_result(
            &json!({"status": "CONFLICT", "current_version": 3}),
            &request
        )
        .is_err());
        let none = json!({"status": "NO_PREVIOUS_VERSION", "current_version": 3});
        assert!(decode_result(&none, &request).is_ok());
        let disabled = json!({"status": "LEARNING_DISABLED", "current_version": 3});
        assert_eq!(
            decode_result(&disabled, &request),
            Ok(RollbackResult::LearningDisabled { current_version: 3 })
        );
        assert!(decode_result(
            &json!({"status": "LEARNING_DISABLED", "current_version": MAX_TIMESTAMP + 1}),
            &request
        )
        .is_err());
        assert!(LEARNING_DISABLED_MESSAGE.contains("learning.enabled is OFF"));
        assert!(UNSUPPORTED_MESSAGE.starts_with(ERROR_UNSUPPORTED));
    }
}
