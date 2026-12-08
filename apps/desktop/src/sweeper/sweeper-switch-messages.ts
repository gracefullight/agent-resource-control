// Lane C (phase-3-closeout): English strings of the Sweeper switch panel.
// Labels are the SRS 15.5 UI labels; refusal causes follow the SRS 19.3
// plain-language style and never offer a retry that cannot succeed.
import type { SetSweepSwitchRequest } from "@/bridge/sweep.types";
import { labelled, localized } from "@/locale/localized-catalog";
import {
  sweeperSwitchLabelsKo,
  sweeperSwitchMessagesKo,
} from "@/sweeper/sweeper-switch-messages.ko";

export type WritableSweeperKey = Exclude<
  SetSweepSwitchRequest["key"],
  "telemetry.enabled"
>;

// SRS 15.5 order. `telemetry.enabled` has its own panel and
// `sweeper.project_roots` follows the registered folders (read-only here).
export const SWEEPER_SWITCH_KEYS: readonly WritableSweeperKey[] = [
  "sweeper.enabled",
  "sweeper.processes",
  "sweeper.browsers",
  "sweeper.conversations",
  "sweeper.worktrees",
  "sweeper.cache",
  "sweeper.shared_cache",
  "sweeper.disk_pressure",
  "sweeper.scan_only",
  "sweeper.build_artifacts",
  "sweeper.dependency_dirs",
  "sweeper.docker",
  "sweeper.docker_named_volumes",
];
export const sweeperSwitchLabelsEn: Readonly<
  Record<WritableSweeperKey, string>
> = {
  "sweeper.enabled": "Auto Sweep Development Junk",
  "sweeper.processes": "Kill Orphan Agent Processes",
  "sweeper.browsers": "Remove Orphan Agent Browsers",
  "sweeper.conversations": "Delete Old Agent Chat Histories",
  "sweeper.worktrees": "Delete Abandoned Worktrees",
  "sweeper.cache": "Clean Rebuildable Caches",
  "sweeper.shared_cache": "Clean Shared Dependency Caches",
  "sweeper.disk_pressure": "Sweep More on Low Disk",
  "sweeper.scan_only": "Scan Only (No Deletion)",
  "sweeper.build_artifacts": "Delete Stale Build Output (30 days)",
  "sweeper.dependency_dirs": "Delete Unused Dependencies (90 days)",
  "sweeper.docker": "Sweep Unused Docker Resources",
  "sweeper.docker_named_volumes": "Also Delete Named Volumes",
};
const sweeperSwitchLabels = localized(
  "sweeperSwitchLabels",
  sweeperSwitchLabelsEn,
  sweeperSwitchLabelsKo,
);
export const SWEEPER_SWITCHES = labelled(
  SWEEPER_SWITCH_KEYS,
  sweeperSwitchLabels,
);

// Turning one of these ON permits permanent deletion. `sweeper.scan_only`
// ON only stops deletion, so it never needs the first-ON notice.
export function isDestructiveSweeperKey(key: WritableSweeperKey): boolean {
  return key !== "sweeper.scan_only";
}

export const sweeperSwitchMessagesEn = {
  title: "Sweeper Switches",
  intro:
    "Each switch shows the setting ARC has confirmed. A change is shown only after ARC accepts it.",
  // SRS 7.3 L624: shown while Agent Resource Control is committed OFF.
  governorHeld:
    "Held: Agent Resource Control is paused. No new cleanup starts.",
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
    LOGIN_ITEM_REFUSED:
      "Not changed: macOS (launchctl) refused to change this login item. Nothing was changed.",
    LOGIN_ITEM_UNAVAILABLE:
      "Not changed: ARC could not reach launchctl or the login item is not installed. Run arcctl setup status. Nothing was changed.",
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
export const SWEEPER_SWITCH_MESSAGES = localized(
  "sweeperSwitchMessages",
  sweeperSwitchMessagesEn,
  sweeperSwitchMessagesKo,
);
