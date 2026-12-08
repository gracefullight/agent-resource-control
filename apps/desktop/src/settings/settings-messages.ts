// Phase 4 Lane C (AT-GUI-02, ADR-004, DEC-020): the switch-only Settings
// catalogue. Labels are the SRS 15.5 UI labels. Every SRS 15.5 key is a
// daemon-confirmed switch (the switch catalogue keys are served by
// policy_switch_get/set like the other policy keys); the locked safety
// policies are plain text, never controls. Limits, windows and thresholds
// are tuned internally and are never inputs.
import type { PolicySwitchKey } from "@/bridge/learning.types";
import { localized } from "@/locale/localized-catalog";
import {
  policySwitchLabelsKo,
  settingsMessagesKo,
} from "@/settings/settings-messages.ko";

export const policySwitchLabelsEn: Readonly<Record<PolicySwitchKey, string>> = {
  "traffic.adaptive": "Adaptive Execution Windows",
  "traffic.foreground_priority": "Prioritize Foreground Work",
  "traffic.start_rate_control": "Smooth Job Bursts",
  "learning.enabled": "Learn Local Workloads",
  "notifications.critical_pressure": "Resource Pressure Alerts",
  "diagnostics.local": "Keep Local Diagnostics",
  "meter.enabled": "Measure Agent Usage",
  "traffic.enabled": "Control Build & Test Traffic",
  "traffic.detect_build": "Detect Builds",
  "traffic.detect_test": "Detect Tests",
  "traffic.detect_lint": "Detect Lint & Typecheck",
  "notifications.cleanup": "Cleanup Summary Notifications",
  "startup.daemon": "Start Governor at Login",
  "startup.desktop": "Show ARC in Menu Bar / Tray",
};
export const POLICY_SWITCH_LABELS = localized(
  "policySwitchLabels",
  policySwitchLabelsEn,
  policySwitchLabelsKo,
);

export const TRAFFIC_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "meter.enabled",
  "traffic.enabled",
  "traffic.detect_build",
  "traffic.detect_test",
  "traffic.detect_lint",
  "traffic.adaptive",
  "traffic.foreground_priority",
  "traffic.start_rate_control",
];
export const LEARNING_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "learning.enabled",
];
// Served by policy_switch_get/policy_switch_set like the other policy keys.
export const PRESSURE_ALERT_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "notifications.critical_pressure",
];
// diagnostics.local (SRS 15.5 L2155): the local diagnostics log switch.
export const DIAGNOSTICS_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "diagnostics.local",
];
// The GC group's cleanup summary notification switch (SRS 15.5).
export const CLEANUP_NOTIFICATION_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "notifications.cleanup",
];
// The login items (SRS 15.5): launchctl may refuse or be unavailable.
export const STARTUP_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "startup.daemon",
  "startup.desktop",
];
export const TELEMETRY_SWITCH_KEYS: readonly "telemetry.enabled"[] = [
  "telemetry.enabled",
];

export const settingsMessagesEn = {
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
  criticalPressureHelp:
    "Off: ARC records no resource pressure alert. On: a critical memory or disk pressure alert is recorded and shown in the Dashboard.",
  diagnosticsHelp:
    "Off: ARC writes no new diagnostics entry; entries already kept are not deleted. On: ARC keeps a small redacted log of errors and refused operations in the ARC data folder on this Mac. Nothing is sent.",
  detectOffHelp: "No effect while Build & Test Traffic control is off",
  learningPausedHelp: "Paused while usage measurement is off",
  trafficOffHelp:
    "Commands run unchanged without queueing. Cleanup keeps running. To pause everything, use Agent Resource Control.",
  startupDesktopHelp:
    "Off: ARC's window and menu bar icon will not open at login. The app that is open now stays open.",
  startupDaemonHelp:
    "Off: the Governor will not start at login. It keeps running until you log out.",
  cleanupNotificationsHelp:
    "Off: ARC records no cleanup summary; cleanup counters still update. On: a summary of each cleanup that deleted something is shown in ARC.",
  meterHelp:
    "Off: ARC stops recording usage; data already recorded is kept. Resource protection keeps running.",
  lockedTitle: "Always on (locked)",
  lockedRule: "{rule} — Always on (locked)",
  lockedHelp:
    "These safety policies are not settings and cannot be turned off.",
} as const;
export const settingsMessages = localized(
  "settingsMessages",
  settingsMessagesEn,
  settingsMessagesKo,
);
