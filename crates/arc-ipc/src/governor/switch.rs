use super::MAX_SAFE_INTEGER;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum GovernorSwitchKey {
    #[serde(rename = "governor.enabled")]
    GovernorEnabled,
    /// Start-rate control (lane C, DEC-013), default ON. Not part of the
    /// desktop contract: it is never sent by the desktop or exported to TypeScript.
    #[serde(rename = "traffic.start_rate_control")]
    #[cfg_attr(test, ts(skip))]
    StartRateControl,
    /// Phase 3 sweep and usage-statistics switches (SRS 15.5). They share
    /// this route without receipts (compare-and-set, like start-rate) and are
    /// not part of the Governor desktop contract; the desktop reaches them
    /// through the `sweep_switch_*` bridge commands.
    #[serde(rename = "sweeper.enabled")]
    #[cfg_attr(test, ts(skip))]
    SweeperEnabled,
    #[serde(rename = "sweeper.scan_only")]
    #[cfg_attr(test, ts(skip))]
    SweeperScanOnly,
    /// Derived: ON with the first registered root, OFF when the last root is
    /// removed. `policy.set_switch` rejects it; `sweep.roots` owns it.
    #[serde(rename = "sweeper.project_roots")]
    #[cfg_attr(test, ts(skip))]
    SweeperProjectRoots,
    #[serde(rename = "sweeper.build_artifacts")]
    #[cfg_attr(test, ts(skip))]
    SweeperBuildArtifacts,
    #[serde(rename = "sweeper.dependency_dirs")]
    #[cfg_attr(test, ts(skip))]
    SweeperDependencyDirs,
    #[serde(rename = "sweeper.docker")]
    #[cfg_attr(test, ts(skip))]
    SweeperDocker,
    #[serde(rename = "sweeper.docker_named_volumes")]
    #[cfg_attr(test, ts(skip))]
    SweeperDockerNamedVolumes,
    #[serde(rename = "telemetry.enabled")]
    #[cfg_attr(test, ts(skip))]
    TelemetryEnabled,
    /// Owned-resources kinds (SRS 15.5, L2137-L2140), default ON: the
    /// Worktree Janitor, the Agent-Owned Browser Reaper and the Process Reaper.
    #[serde(rename = "sweeper.worktrees")]
    #[cfg_attr(test, ts(skip))]
    SweeperWorktrees,
    #[serde(rename = "sweeper.browsers")]
    #[cfg_attr(test, ts(skip))]
    SweeperBrowsers,
    #[serde(rename = "sweeper.processes")]
    #[cfg_attr(test, ts(skip))]
    SweeperProcesses,
    /// Conversation GC and Cache / Artifact GC (SRS 15.5, L2139-L2143):
    /// conversations, cache and disk pressure default ON; shared dependency
    /// caches default OFF.
    #[serde(rename = "sweeper.conversations")]
    #[cfg_attr(test, ts(skip))]
    SweeperConversations,
    #[serde(rename = "sweeper.cache")]
    #[cfg_attr(test, ts(skip))]
    SweeperCache,
    #[serde(rename = "sweeper.shared_cache")]
    #[cfg_attr(test, ts(skip))]
    SweeperSharedCache,
    #[serde(rename = "sweeper.disk_pressure")]
    #[cfg_attr(test, ts(skip))]
    SweeperDiskPressure,
    /// Phase 4 self-tuning (SRS 15.5, L2132 and L2135), default ON: the
    /// online cost model and the Adaptive Execution Windows. Compare-and-set
    /// without receipts on this route, like start-rate; the desktop reaches
    /// them through the `policy_switch_*` bridge commands.
    #[serde(rename = "learning.enabled")]
    #[cfg_attr(test, ts(skip))]
    LearningEnabled,
    #[serde(rename = "traffic.adaptive")]
    #[cfg_attr(test, ts(skip))]
    TrafficAdaptive,
    /// Prioritize Foreground Work (SRS 15.5 L2133, TRF-010), default ON, on
    /// the same compare-and-set route as the learning keys.
    #[serde(rename = "traffic.foreground_priority")]
    #[cfg_attr(test, ts(skip))]
    ForegroundPriority,
    /// Resource Pressure Alerts (SRS 15.5 L2154), default ON, on the same
    /// compare-and-set route; the desktop reaches it through the
    /// `policy_switch_*` bridge commands (Phase 4 traffic polish).
    #[serde(rename = "notifications.critical_pressure")]
    #[cfg_attr(test, ts(skip))]
    CriticalPressureAlerts,
    /// Keep Local Diagnostics (SRS 15.5 L2155), default ON, on the same
    /// compare-and-set route (Phase 4 closeout).
    #[serde(rename = "diagnostics.local")]
    #[cfg_attr(test, ts(skip))]
    LocalDiagnostics,
}

impl GovernorSwitchKey {
    /// The Phase 3 sweep and usage-statistics keys, in SRS 15.5 order.
    pub const SWEEP: [Self; 15] = [
        Self::SweeperEnabled,
        Self::SweeperScanOnly,
        Self::SweeperProjectRoots,
        Self::SweeperBuildArtifacts,
        Self::SweeperDependencyDirs,
        Self::SweeperDocker,
        Self::SweeperDockerNamedVolumes,
        Self::TelemetryEnabled,
        Self::SweeperWorktrees,
        Self::SweeperBrowsers,
        Self::SweeperProcesses,
        Self::SweeperConversations,
        Self::SweeperCache,
        Self::SweeperSharedCache,
        Self::SweeperDiskPressure,
    ];
    /// The Phase 4 learning keys, in SRS 15.5 order.
    pub const LEARNING: [Self; 2] = [Self::TrafficAdaptive, Self::LearningEnabled];
    /// The Traffic and learning keys the desktop's `policy_switch_*` bridge
    /// commands serve, in SRS 15.5 order.
    pub const POLICY: [Self; 4] = [
        Self::TrafficAdaptive,
        Self::ForegroundPriority,
        Self::StartRateControl,
        Self::LearningEnabled,
    ];
    /// The notification keys, in SRS 15.5 order.
    pub const NOTIFICATIONS: [Self; 1] = [Self::CriticalPressureAlerts];
    /// The local diagnostics keys, in SRS 15.5 order.
    pub const DIAGNOSTICS: [Self; 1] = [Self::LocalDiagnostics];
    /// The SRS 15.5 initial value; a missing row reads as this at revision 0.
    pub const fn default_enabled(self) -> bool {
        !matches!(
            self,
            Self::SweeperScanOnly
                | Self::SweeperProjectRoots
                | Self::SweeperDependencyDirs
                | Self::SweeperDockerNamedVolumes
                | Self::SweeperSharedCache
        )
    }
    pub const fn is_sweep(self) -> bool {
        !matches!(
            self,
            Self::GovernorEnabled
                | Self::StartRateControl
                | Self::LearningEnabled
                | Self::TrafficAdaptive
                | Self::ForegroundPriority
                | Self::CriticalPressureAlerts
                | Self::LocalDiagnostics
        )
    }
    /// `learning.enabled` or `traffic.adaptive` (Phase 4).
    pub const fn is_learning(self) -> bool {
        matches!(self, Self::LearningEnabled | Self::TrafficAdaptive)
    }
    /// A key on the Phase 4 receipt-less compare-and-set route.
    pub const fn is_phase4(self) -> bool {
        self.is_learning()
            || matches!(
                self,
                Self::ForegroundPriority | Self::CriticalPressureAlerts | Self::LocalDiagnostics
            )
    }
    /// The stored `policy_states.key`, equal to the wire name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GovernorEnabled => "governor.enabled",
            Self::StartRateControl => "traffic.start_rate_control",
            Self::SweeperEnabled => "sweeper.enabled",
            Self::SweeperScanOnly => "sweeper.scan_only",
            Self::SweeperProjectRoots => "sweeper.project_roots",
            Self::SweeperBuildArtifacts => "sweeper.build_artifacts",
            Self::SweeperDependencyDirs => "sweeper.dependency_dirs",
            Self::SweeperDocker => "sweeper.docker",
            Self::SweeperDockerNamedVolumes => "sweeper.docker_named_volumes",
            Self::TelemetryEnabled => "telemetry.enabled",
            Self::SweeperWorktrees => "sweeper.worktrees",
            Self::SweeperBrowsers => "sweeper.browsers",
            Self::SweeperProcesses => "sweeper.processes",
            Self::SweeperConversations => "sweeper.conversations",
            Self::SweeperCache => "sweeper.cache",
            Self::SweeperSharedCache => "sweeper.shared_cache",
            Self::SweeperDiskPressure => "sweeper.disk_pressure",
            Self::LearningEnabled => "learning.enabled",
            Self::TrafficAdaptive => "traffic.adaptive",
            Self::ForegroundPriority => "traffic.foreground_priority",
            Self::CriticalPressureAlerts => "notifications.critical_pressure",
            Self::LocalDiagnostics => "diagnostics.local",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct GovernorSwitchState {
    pub key: GovernorSwitchKey,
    pub enabled: bool,
    #[cfg_attr(test, ts(type = "number"))]
    pub revision: u64,
    /// Absent only for the default ON/revision-0 state, never a guessed OFF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub updated_at_ms: Option<u64>,
}
impl Default for GovernorSwitchState {
    fn default() -> Self {
        Self {
            key: GovernorSwitchKey::GovernorEnabled,
            enabled: true,
            revision: 0,
            updated_at_ms: None,
        }
    }
}
impl GovernorSwitchState {
    /// The never-written state of `key`: its SRS 15.5 default at revision 0.
    pub fn default_for(key: GovernorSwitchKey) -> Self {
        Self {
            key,
            enabled: key.default_enabled(),
            revision: 0,
            updated_at_ms: None,
        }
    }
    pub fn is_valid(&self) -> bool {
        self.revision <= MAX_SAFE_INTEGER
            && match self.updated_at_ms {
                Some(at) => at <= MAX_SAFE_INTEGER,
                None => self.enabled == self.key.default_enabled() && self.revision == 0,
            }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct GetGovernorSwitchRequest {
    pub key: GovernorSwitchKey,
    /// Read back the committed receipt after an uncertain acknowledgment.
    /// Absence of a receipt is NOT evidence that a write cannot still commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutation_id: Option<String>,
}
impl Default for GetGovernorSwitchRequest {
    fn default() -> Self {
        Self {
            key: GovernorSwitchKey::GovernorEnabled,
            mutation_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct GovernorSwitchReadResult {
    pub switch: GovernorSwitchState,
    /// If present, the original committed result with replayed=true; the current
    /// switch above can be newer. If absent, the request outcome remains unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutation_result: Option<GovernorMutationResult>,
}
impl GovernorSwitchReadResult {
    pub fn is_valid_for(&self, query: &GetGovernorSwitchRequest) -> bool {
        if !self.switch.is_valid()
            || query
                .mutation_id
                .as_ref()
                .is_some_and(|id| mutation_base(id).is_none())
        {
            return false;
        }
        match &self.mutation_result {
            None => true,
            Some(
                result @ GovernorMutationResult::Committed {
                    mutation_id,
                    replayed: true,
                    ..
                },
            ) if query.mutation_id.as_ref() == Some(mutation_id) => {
                let Some(expected_revision) = mutation_base(mutation_id) else {
                    return false;
                };
                result.switch().revision <= self.switch.revision
                    && (result.switch().revision != self.switch.revision
                        || result.switch() == &self.switch)
                    && result.is_valid_for(&SetGovernorSwitchRequest {
                        key: GovernorSwitchKey::GovernorEnabled,
                        enabled: result.switch().enabled,
                        expected_revision,
                        mutation_id: mutation_id.clone(),
                    })
            }
            Some(_) => false,
        }
    }
}

pub(super) fn mutation_base(id: &str) -> Option<u64> {
    let (revision, nonce) = id.split_once('-')?;
    let value: u64 = revision.parse().ok()?;
    (value <= MAX_SAFE_INTEGER && revision == value.to_string() && valid_release_id(nonce))
        .then_some(value)
}

/// The mutation ID is `<expected_revision>-<32 lowercase hex digits>`.
/// Binding it to its immutable CAS base makes an evicted old receipt safe:
/// it can only encounter a stale revision, never become a fresh mutation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SetGovernorSwitchRequest {
    pub key: GovernorSwitchKey,
    pub enabled: bool,
    #[cfg_attr(test, ts(type = "number"))]
    pub expected_revision: u64,
    pub mutation_id: String,
}
impl SetGovernorSwitchRequest {
    pub fn is_valid(&self) -> bool {
        mutation_base(&self.mutation_id) == Some(self.expected_revision)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum GovernorConflictReason {
    RevisionConflict,
    MutationIdConflict,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum GovernorRejectionReason {
    RevisionExhausted,
    ReceiptCapacity,
}

/// Only committed acknowledgments and confirmed no-effect outcomes belong here.
/// Transport loss, timeout and generic DB_BUSY are NOT Rejected results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "SCREAMING_SNAKE_CASE",
    deny_unknown_fields
)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum GovernorMutationResult {
    Committed {
        mutation_id: String,
        switch: GovernorSwitchState,
        changed: bool,
        /// Replays contain the original committed state, possibly historical.
        replayed: bool,
    },
    Conflict {
        mutation_id: String,
        switch: GovernorSwitchState,
        reason: GovernorConflictReason,
    },
    Rejected {
        mutation_id: String,
        switch: GovernorSwitchState,
        reason: GovernorRejectionReason,
    },
}
impl GovernorMutationResult {
    pub fn switch(&self) -> &GovernorSwitchState {
        match self {
            Self::Committed { switch, .. }
            | Self::Conflict { switch, .. }
            | Self::Rejected { switch, .. } => switch,
        }
    }
    pub fn is_valid_for(&self, request: &SetGovernorSwitchRequest) -> bool {
        if !request.is_valid() || !self.switch().is_valid() {
            return false;
        }
        let id = match self {
            Self::Committed {
                mutation_id,
                switch,
                changed,
                ..
            } => {
                let expected = request.expected_revision.checked_add(u64::from(*changed));
                if switch.enabled != request.enabled || Some(switch.revision) != expected {
                    return false;
                }
                mutation_id
            }
            Self::Conflict {
                mutation_id,
                switch,
                reason,
            } => {
                if *reason == GovernorConflictReason::RevisionConflict
                    && switch.revision == request.expected_revision
                {
                    return false;
                }
                mutation_id
            }
            Self::Rejected {
                mutation_id,
                switch,
                reason,
            } => {
                if switch.revision != request.expected_revision
                    || (*reason == GovernorRejectionReason::RevisionExhausted
                        && (switch.revision != MAX_SAFE_INTEGER
                            || switch.enabled == request.enabled))
                {
                    return false;
                }
                mutation_id
            }
        };
        id == &request.mutation_id
    }
}

pub(super) fn valid_release_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
