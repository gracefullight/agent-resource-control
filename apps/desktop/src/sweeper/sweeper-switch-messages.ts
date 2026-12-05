// Lane C (phase-3-closeout): English strings of the Sweeper switch panel.
// Labels are the SRS 15.5 UI labels; refusal causes follow the SRS 19.3
// plain-language style and never offer a retry that cannot succeed.
import type { SetSweepSwitchRequest } from "@/bridge/sweep.types";

export type WritableSweeperKey = Exclude<
  SetSweepSwitchRequest["key"],
  "telemetry.enabled"
>;

// SRS 15.5 order. `telemetry.enabled` has its own panel and
// `sweeper.project_roots` follows the registered folders (read-only here).
export const SWEEPER_SWITCHES: readonly {
  key: WritableSweeperKey;
  label: string;
}[] = [
  { key: "sweeper.enabled", label: "Auto Sweep Development Junk" },
  { key: "sweeper.processes", label: "Kill Orphan Agent Processes" },
  { key: "sweeper.browsers", label: "Remove Orphan Agent Browsers" },
  { key: "sweeper.conversations", label: "Delete Old Agent Chat Histories" },
  { key: "sweeper.worktrees", label: "Delete Abandoned Worktrees" },
  { key: "sweeper.cache", label: "Clean Rebuildable Caches" },
  { key: "sweeper.shared_cache", label: "Clean Shared Dependency Caches" },
  { key: "sweeper.disk_pressure", label: "Sweep More on Low Disk" },
  { key: "sweeper.scan_only", label: "Scan Only (No Deletion)" },
  {
    key: "sweeper.build_artifacts",
    label: "Delete Stale Build Output (30 days)",
  },
  {
    key: "sweeper.dependency_dirs",
    label: "Delete Unused Dependencies (90 days)",
  },
  { key: "sweeper.docker", label: "Sweep Unused Docker Resources" },
  { key: "sweeper.docker_named_volumes", label: "Also Delete Named Volumes" },
];

// Turning one of these ON permits permanent deletion. `sweeper.scan_only`
// ON only stops deletion, so it never needs the first-ON notice.
export function isDestructiveSweeperKey(key: WritableSweeperKey): boolean {
  return key !== "sweeper.scan_only";
}

export const SWEEPER_SWITCH_MESSAGES = {
  title: "Sweeper Switches",
  intro:
    "Each switch shows the setting ARC has confirmed. A change is shown only after ARC accepts it.",
  projectRootsLabel: "Sweep My Project Folders",
  projectRoots:
    "Follows the folders you register in the project folders section below; it cannot be switched here.",
  projectRootsOn: "On",
  projectRootsOff: "Off",
  lockedTitle: "Always-on safety rules",
  locked: [
    "Remote CI is never touched",
    "Active agent sessions are protected",
    "Personal browser profiles are protected",
    "Nothing is deleted without proven ownership",
    "Main worktrees are protected",
  ],
  checking: "Checking…",
  applying: "Applying…",
  on: "On",
  off: "Off",
  unavailable: "The current setting could not be read.",
  causes: {
    REVISION_EXHAUSTED:
      "Not changed: ARC can no longer record changes to this switch. Nothing was changed.",
    RECEIPT_CAPACITY:
      "Not changed: too many recent changes. Try again shortly.",
    REVISION_CONFLICT:
      "Not changed: this switch was changed elsewhere (for example arcctl). Showing the current setting.",
    MUTATION_ID_CONFLICT:
      "Not changed: ARC already recorded a different change under this request. Showing the current setting.",
  },
  busy: "Not changed: ARC was busy and did not apply the change. Try again.",
  outcomeUnknown:
    "Outcome unknown: ARC could not confirm the change. Showing the setting read again from ARC.",
  outcomeUnknownStale:
    "Outcome unknown: ARC could not confirm the change, and the setting could not be read again.",
  noticeTitle: "Before you turn on automatic deletion",
  noticeIntro:
    "Switches on this panel permanently remove development leftovers that ARC proves agents created:",
  noticeConfirm: "Turn on",
  noticeCancel: "Keep off",
} as const;
