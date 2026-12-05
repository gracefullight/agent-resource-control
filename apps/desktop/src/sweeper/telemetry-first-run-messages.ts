// NFR-020: the first-run usage-statistics panel text (SRS 15.5, 17.5,
// DEC-027) and its startup gate. It lists every collected item, what is never
// collected and the destructive sweep classes.
import { localized } from "@/locale/localized-catalog";
import { telemetryFirstRunMessagesKo } from "@/sweeper/telemetry-first-run-messages.ko";

export const telemetryFirstRunMessagesEn = {
  title: "Share Anonymous Usage Statistics",
  intro:
    "ARC's background service sends anonymous, aggregate usage statistics. This window never sends anything itself. You can turn this off now or at any time.",
  collectedTitle: "Collected",
  collected: [
    "App and daemon version",
    "OS type and architecture",
    "Switch states",
    "Sweep counts and reclaimed size (ranges)",
    "Command classification counts",
    "Error codes",
    "A random install ID that resets when you reinstall",
  ],
  neverTitle: "Never collected",
  never: [
    "paths",
    "file names",
    "argv",
    "project names",
    "user names",
    "PIDs",
    "chat text",
    "environment variables",
    "IP addresses",
  ],
  sweepTitle: "Automatic cleanup",
  sweep: [
    "Build outputs in registered project folders after 30 days of inactivity",
    "Dependency folders after 90 days, only when switched on",
    "Unused Docker images and stopped containers after 30 days",
    "Unattached anonymous Docker volumes after 90 days; named volumes stay off",
    "Agent chat histories stored on this Mac, after a period of inactivity",
    "Rebuildable caches in folders where agents ran builds; shared dependency caches stay off",
  ],
  permanent: "Permanent removal, no Trash.",
  keep: "Keep sharing",
  off: "Turn off sharing",
  checking: "Checking the current setting…",
  on: "Anonymous usage statistics are on.",
  offStatus:
    "Anonymous usage statistics are off. Unsent events were discarded.",
  unavailable: "The current setting could not be read.",
  failed: "The setting was not changed. Try again.",
  applying: "Applying…",
  saved: "Your choice is saved. Change it any time in Sweeper & Privacy.",
  dismiss: "Dismiss",
} as const;
export const TELEMETRY_FIRST_RUN_MESSAGES = localized(
  "telemetryFirstRunMessages",
  telemetryFirstRunMessagesEn,
  telemetryFirstRunMessagesKo,
);
