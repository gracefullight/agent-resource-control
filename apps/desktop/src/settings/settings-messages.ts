// Phase 4 Lane C (AT-GUI-02, ADR-004, DEC-020): the switch-only Settings
// catalogue. Labels are the SRS 15.5 UI labels. Only keys the daemon
// implements are switches; every other SRS 15.5 key is plain text, never a
// control, and the locked safety policies are text. Limits, windows and
// thresholds are tuned internally and are never inputs.
import type { PolicySwitchKey } from "@/bridge/learning.types";

export const POLICY_SWITCH_LABELS: Readonly<Record<PolicySwitchKey, string>> = {
  "traffic.adaptive": "Adaptive Execution Windows",
  "traffic.foreground_priority": "Prioritize Foreground Work",
  "traffic.start_rate_control": "Smooth Job Bursts",
  "learning.enabled": "Learn Local Workloads",
};

export const TRAFFIC_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "traffic.adaptive",
  "traffic.foreground_priority",
  "traffic.start_rate_control",
];
export const LEARNING_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "learning.enabled",
];
export const TELEMETRY_SWITCH_KEYS: readonly "telemetry.enabled"[] = [
  "telemetry.enabled",
];

// SRS 15.5 keys without a daemon switch in this version, by group.
export const UNAVAILABLE_SETTINGS = {
  traffic: [
    { key: "meter.enabled", label: "Measure Agent Usage" },
    { key: "traffic.enabled", label: "Control Build & Test Traffic" },
    { key: "traffic.detect_build", label: "Detect Builds" },
    { key: "traffic.detect_test", label: "Detect Tests" },
    { key: "traffic.detect_lint", label: "Detect Lint & Typecheck" },
  ],
  gc: [
    { key: "notifications.cleanup", label: "Cleanup Summary Notifications" },
  ],
  system: [
    { key: "startup.daemon", label: "Start Governor at Login" },
    { key: "startup.desktop", label: "Show ARC in Menu Bar / Tray" },
    {
      key: "notifications.critical_pressure",
      label: "Resource Pressure Alerts",
    },
    { key: "diagnostics.local", label: "Keep Local Diagnostics" },
  ],
} as const;

export const settingsMessages = {
  title: "Settings",
  intro:
    "Every policy is a switch. Each switch shows the setting ARC has confirmed; a change is shown only after ARC accepts it. Limits, execution windows and thresholds are tuned automatically on this Mac.",
  trafficGroup: "Build, Test and Traffic",
  learningGroup: "Learning",
  gcGroup: "GC (Sweeper)",
  systemGroup: "Privacy and System",
  telemetryLabel: "Share Anonymous Usage Statistics",
  adaptivePaused: "Adaptive windows paused while learning is off",
  foregroundDefaultHeadroom:
    "Foreground preference uses its default headroom while learning is off",
  learningLocal:
    "Learned estimates come only from builds and tests on this Mac and stay on it.",
  notAvailable: "Not available in this version",
  notAvailableTitle: "Not available in this version",
  lockedTitle: "Always on (locked)",
  lockedHelp:
    "These safety policies are not settings and cannot be turned off.",
} as const;
