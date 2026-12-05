//! The typed Sweeper metrics read (`sweep.metrics`, `arcctl sweep metrics`).
//!
//! Frozen by the headless-Sweeper contract. `gc.process.terminated` (SRS
//! 10.2, MET-020) counts distinct managed-process resources whose persisted
//! Reaper decisions include `RECLAIMED` with reason
//! `TERMINATION_CONFIRMED`: a signal request alone, an unconfirmed or
//! unattributed termination and a protected process never count, and a
//! repeated pass or a daemon restart cannot count one resource twice. A
//! failed read is an error (`SWEEP_UNAVAILABLE`), never zero.
//!
//! Owned-resources contract (additive): `worktree.disk.footprint_bytes`
//! (MET-011), `gc.worktree.removed` (MET-021), `browser.profile.footprint_bytes`
//! (MET-012, agent-owned profiles only) and `gc.browser.removed` (MET-022).
//! Each is computed by its lane's function. A zero value is omitted on the
//! wire and decodes as zero, so a reply in which the new kinds have nothing
//! keeps the exact one-field shape an older decoder accepts.
//!
//! Conversation-cache contract (additive, same zero-omitted rule):
//! `gc.conversation.removed` (MET-023, Lane A's `conversation::removed`),
//! `gc.skipped.protected` (MET-030) and `gc.reclaimed.allocated_bytes`
//! (MET-019), both read from the single recording point
//! `arc_storage::gc_ledger::outcomes` (Lane C).
use super::{decode, MAX_RESULT_BYTES};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const METRIC_PROCESS_TERMINATED: &str = "gc.process.terminated";
pub const METRIC_WORKTREE_FOOTPRINT: &str = "worktree.disk.footprint_bytes";
pub const METRIC_WORKTREE_REMOVED: &str = "gc.worktree.removed";
pub const METRIC_BROWSER_FOOTPRINT: &str = "browser.profile.footprint_bytes";
pub const METRIC_BROWSER_REMOVED: &str = "gc.browser.removed";
pub const METRIC_CONVERSATION_REMOVED: &str = "gc.conversation.removed";
pub const METRIC_SKIPPED_PROTECTED: &str = "gc.skipped.protected";
pub const METRIC_RECLAIMED_ALLOCATED: &str = "gc.reclaimed.allocated_bytes";

fn zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricsResult {
    /// Confirmed orphan terminations.
    #[serde(rename = "gc.process.terminated")]
    pub process_terminated: u64,
    /// Measured allocated bytes of the tracked agent Worktrees (Lane A).
    #[serde(
        rename = "worktree.disk.footprint_bytes",
        default,
        skip_serializing_if = "zero"
    )]
    pub worktree_footprint_bytes: u64,
    /// Git Worktrees reclaimed and verified (Lane A).
    #[serde(rename = "gc.worktree.removed", default, skip_serializing_if = "zero")]
    pub worktree_removed: u64,
    /// Measured allocated bytes of agent-owned browser profiles (Lane B).
    #[serde(
        rename = "browser.profile.footprint_bytes",
        default,
        skip_serializing_if = "zero"
    )]
    pub browser_footprint_bytes: u64,
    /// Agent-owned browser profiles reclaimed and verified (Lane B).
    #[serde(rename = "gc.browser.removed", default, skip_serializing_if = "zero")]
    pub browser_removed: u64,
    /// Local chat records deleted and verified (Lane A).
    #[serde(
        rename = "gc.conversation.removed",
        default,
        skip_serializing_if = "zero"
    )]
    pub conversation_removed: u64,
    /// Protected skips, one per skip audit row (Lane C).
    #[serde(rename = "gc.skipped.protected", default, skip_serializing_if = "zero")]
    pub skipped_protected: u64,
    /// Measured allocated bytes reclaimed by real deletes only (Lane C).
    #[serde(
        rename = "gc.reclaimed.allocated_bytes",
        default,
        skip_serializing_if = "zero"
    )]
    pub reclaimed_allocated_bytes: u64,
}

pub fn decode_metrics_result(value: &Value) -> Result<MetricsResult, &'static str> {
    decode(value, MAX_RESULT_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn new_metrics_are_additive_and_a_zero_keeps_the_one_field_shape() {
        let only = MetricsResult {
            process_terminated: 2,
            ..MetricsResult::default()
        };
        assert_eq!(json!(only), json!({"gc.process.terminated": 2}));
        assert_eq!(decode_metrics_result(&json!(only)).unwrap(), only);
        let all = MetricsResult {
            process_terminated: 1,
            worktree_footprint_bytes: 4096,
            worktree_removed: 2,
            browser_footprint_bytes: 8192,
            browser_removed: 3,
            conversation_removed: 4,
            skipped_protected: 5,
            reclaimed_allocated_bytes: 6,
        };
        let value = json!(all);
        for name in [
            METRIC_PROCESS_TERMINATED,
            METRIC_WORKTREE_FOOTPRINT,
            METRIC_WORKTREE_REMOVED,
            METRIC_BROWSER_FOOTPRINT,
            METRIC_BROWSER_REMOVED,
            METRIC_CONVERSATION_REMOVED,
            METRIC_SKIPPED_PROTECTED,
            METRIC_RECLAIMED_ALLOCATED,
        ] {
            assert!(value.get(name).is_some(), "{name}: {value}");
        }
        assert_eq!(decode_metrics_result(&value).unwrap(), all);
        assert!(decode_metrics_result(&json!({"gc.process.terminated": 1, "x": 1})).is_err());
        assert!(decode_metrics_result(&json!({"gc.worktree.removed": 1})).is_err());
    }
}
