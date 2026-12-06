// Phase 4 Lane C (AT-GUI-02, ADR-004, DEC-020): the switch-only Settings
// catalogue. Labels are the SRS 15.5 UI labels. Only keys the daemon
// implements are switches; every other SRS 15.5 key is plain text, never a
// control, and the locked safety policies are text. Limits, windows and
// thresholds are tuned internally and are never inputs.
import type { PolicySwitchKey } from "@/bridge/learning.types";
import { labelled, localized } from "@/locale/localized-catalog";
import {
  policySwitchLabelsKo,
  settingsMessagesKo,
  unavailableSettingLabelsKo,
} from "@/settings/settings-messages.ko";

export const policySwitchLabelsEn: Readonly<Record<PolicySwitchKey, string>> = {
  "traffic.adaptive": "Adaptive Execution Windows",
  "traffic.foreground_priority": "Prioritize Foreground Work",
  "traffic.start_rate_control": "Smooth Job Bursts",
  "learning.enabled": "Learn Local Workloads",
  "notifications.critical_pressure": "Resource Pressure Alerts",
  "diagnostics.local": "Keep Local Diagnostics",
};
export const POLICY_SWITCH_LABELS = localized(
  "policySwitchLabels",
  policySwitchLabelsEn,
  policySwitchLabelsKo,
);

export const TRAFFIC_SWITCH_KEYS: readonly PolicySwitchKey[] = [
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
export const TELEMETRY_SWITCH_KEYS: readonly "telemetry.enabled"[] = [
  "telemetry.enabled",
];

// SRS 15.5 keys without a daemon switch in this version, by group.
const UNAVAILABLE_KEYS = {
  traffic: [
    "meter.enabled",
    "traffic.enabled",
    "traffic.detect_build",
    "traffic.detect_test",
    "traffic.detect_lint",
  ],
  gc: ["notifications.cleanup"],
  system: ["startup.daemon", "startup.desktop"],
} as const;
export type UnavailableSettingKey =
  (typeof UNAVAILABLE_KEYS)[keyof typeof UNAVAILABLE_KEYS][number];

export const unavailableSettingLabelsEn: Readonly<
  Record<UnavailableSettingKey, string>
> = {
  "meter.enabled": "Measure Agent Usage",
  "traffic.enabled": "Control Build & Test Traffic",
  "traffic.detect_build": "Detect Builds",
  "traffic.detect_test": "Detect Tests",
  "traffic.detect_lint": "Detect Lint & Typecheck",
  "notifications.cleanup": "Cleanup Summary Notifications",
  "startup.daemon": "Start Governor at Login",
  "startup.desktop": "Show ARC in Menu Bar / Tray",
};
const unavailableSettingLabels = localized(
  "unavailableSettingLabels",
  unavailableSettingLabelsEn,
  unavailableSettingLabelsKo,
);
export const UNAVAILABLE_SETTINGS = {
  traffic: labelled(UNAVAILABLE_KEYS.traffic, unavailableSettingLabels),
  gc: labelled(UNAVAILABLE_KEYS.gc, unavailableSettingLabels),
  system: labelled(UNAVAILABLE_KEYS.system, unavailableSettingLabels),
} as const;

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
  notAvailableTitle: "{title}: Not available in this version",
  unavailableEntry: "{label} — Not available in this version",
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
