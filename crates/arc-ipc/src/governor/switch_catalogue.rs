//! The `GovernorSwitchKey` groups and their SRS 15.5 meaning, kept beside
//! `switch.rs` so the enum file stays small.
//!
//! Routing (frozen in `.arc-verify/switch-catalogue/contract.md`):
//! `governor.enabled` uses the receipt route; `traffic.start_rate_control`
//! its own compare-and-set; [`GovernorSwitchKey::SWEEP`] the sweep route
//! (an allow-list, [`GovernorSwitchKey::is_sweep`]); every other key the
//! receipt-less compare-and-set route [`GovernorSwitchKey::is_phase4`].
use super::GovernorSwitchKey;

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
    /// The switch-catalogue keys (SRS 15.5 L2126-L2131, L2151-L2153), in
    /// SRS order. All default ON; all on the receipt-less compare-and-set
    /// route and the `policy_switch_*` bridge commands.
    pub const CATALOGUE: [Self; 8] = [
        Self::MeterEnabled,
        Self::TrafficEnabled,
        Self::DetectBuild,
        Self::DetectTest,
        Self::DetectLint,
        Self::StartupDaemon,
        Self::StartupDesktop,
        Self::CleanupNotifications,
    ];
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
    /// A key of [`Self::SWEEP`] (an allow-list: a new key is never a sweep key).
    pub const fn is_sweep(self) -> bool {
        matches!(
            self,
            Self::SweeperEnabled
                | Self::SweeperScanOnly
                | Self::SweeperProjectRoots
                | Self::SweeperBuildArtifacts
                | Self::SweeperDependencyDirs
                | Self::SweeperDocker
                | Self::SweeperDockerNamedVolumes
                | Self::TelemetryEnabled
                | Self::SweeperWorktrees
                | Self::SweeperBrowsers
                | Self::SweeperProcesses
                | Self::SweeperConversations
                | Self::SweeperCache
                | Self::SweeperSharedCache
                | Self::SweeperDiskPressure
        )
    }
    /// `learning.enabled` or `traffic.adaptive` (Phase 4).
    pub const fn is_learning(self) -> bool {
        matches!(self, Self::LearningEnabled | Self::TrafficAdaptive)
    }
    /// A key of [`Self::CATALOGUE`].
    pub const fn is_catalogue(self) -> bool {
        matches!(
            self,
            Self::MeterEnabled
                | Self::TrafficEnabled
                | Self::DetectBuild
                | Self::DetectTest
                | Self::DetectLint
                | Self::StartupDaemon
                | Self::StartupDesktop
                | Self::CleanupNotifications
        )
    }
    /// A key on the receipt-less compare-and-set route (Phase 4 keys and,
    /// since the switch-catalogue contract, [`Self::CATALOGUE`]).
    pub const fn is_phase4(self) -> bool {
        self.is_learning()
            || self.is_catalogue()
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
            Self::MeterEnabled => "meter.enabled",
            Self::TrafficEnabled => "traffic.enabled",
            Self::DetectBuild => "traffic.detect_build",
            Self::DetectTest => "traffic.detect_test",
            Self::DetectLint => "traffic.detect_lint",
            Self::StartupDaemon => "startup.daemon",
            Self::StartupDesktop => "startup.desktop",
            Self::CleanupNotifications => "notifications.cleanup",
        }
    }
}
