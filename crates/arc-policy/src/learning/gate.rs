//! The shared learning gate (SRS 15.5, 11.7 step 5; POL-010).
//!
//! `learning.enabled` OFF freezes every learned estimate and adaptive
//! window: no statistics row, prediction error or window changes, and
//! admission uses the last safe static (L0) policy. `traffic.adaptive` OFF
//! keeps the static windows while the cost model may still learn.
//! Storage reads both switches inside the caller's transaction
//! (`arc_storage::learning::gate`).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearningGate {
    /// `learning.enabled` (default ON).
    pub learning_enabled: bool,
    /// `traffic.adaptive` (default ON).
    pub adaptive_enabled: bool,
}

impl Default for LearningGate {
    /// Both SRS 15.5 defaults are ON.
    fn default() -> Self {
        Self {
            learning_enabled: true,
            adaptive_enabled: true,
        }
    }
}

impl LearningGate {
    /// Learned estimates may be updated and applied.
    pub const fn learning_active(self) -> bool {
        self.learning_enabled
    }
    /// Adaptive windows may be updated and applied: both switches ON.
    pub const fn adaptive_active(self) -> bool {
        self.learning_enabled && self.adaptive_enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learning_off_freezes_adaptation_and_adaptive_off_keeps_learning() {
        let gate = |learning_enabled, adaptive_enabled| LearningGate {
            learning_enabled,
            adaptive_enabled,
        };
        assert_eq!(LearningGate::default(), gate(true, true));
        assert!(gate(true, true).learning_active() && gate(true, true).adaptive_active());
        assert!(gate(true, false).learning_active() && !gate(true, false).adaptive_active());
        assert!(!gate(false, true).learning_active() && !gate(false, true).adaptive_active());
        assert!(!gate(false, false).learning_active() && !gate(false, false).adaptive_active());
    }
}
