// NFR-020: the text of the Project Sweep folder settings (SWP-026). The
// specific refusal reason stays on the CLI (arcctl sweep roots); a sent
// mutation whose reply is lost reaches the WebView as `uncertain`, and the
// folder list is read again, never assumed.
import { localized } from "@/locale/localized-catalog";
import { sweeperRootsMessagesKo } from "@/sweeper/sweeper-roots-messages.ko";

export const sweeperRootsMessagesEn = {
  title: "Sweep My Project Folders",
  help: "ARC scans Git repositories under each registered folder every 24 hours and deletes only gitignored, known generated paths.",
  empty: "No project folders registered. Sweep My Project Folders is off.",
  on: "Sweep My Project Folders is on.",
  off: "Sweep My Project Folders is off.",
  checking: "Checking registered folders…",
  pathLabel: "Folder path",
  add: "Add folder",
  pause: "Pause",
  resume: "Resume",
  remove: "Remove",
  active: "Active",
  paused: "Paused",
  rootLine: "{state} · last scan {last} · next scan {next}",
  notYet: "not yet",
  figureCandidates: "{count} candidates",
  figureProtected: "{count} protected",
  figureProtectedWithReason: "{count} protected ({reason})",
  figureReclaimed: "{size} reclaimed",
  noticeTitle: "Before you register this folder",
  noticeHeading: "Before you register this folder: {path}",
  noticeBuild:
    "build output (target/, dist/, build/, .next/ …) inactive for 30 days",
  noticeDeps:
    "dependency directories (node_modules/, .venv/ …) inactive for 90 days, only when Delete Unused Dependencies is ON",
  noticeDepsLine: "{deps} ({state})",
  depsUnknown: "currently unknown",
  depsOn: "currently ON",
  depsOff: "currently OFF",
  noticeKeep:
    "Tracked files, .env and every gitignored file outside this catalogue are never deleted.",
  noticePermanent:
    "Permanent removal: deleted files do not go to the Trash and cannot be undone.",
  noticeControl: "Pause or remove a folder here at any time.",
  refused:
    "The daemon refused the change. Check that the folder exists and is not inside, or containing, another registered folder.",
  refusedWithCode:
    "The daemon refused the change. Check that the folder exists and is not inside, or containing, another registered folder. ({code})",
  uncertain:
    "ARC could not confirm the change. The folder list below was read again from the daemon; if the change is missing, check that the folder exists and is not inside, or containing, another registered folder.",
  stale: "The folder list could not be read again and may be out of date.",
  unavailable: "The daemon is not reachable. Try again once it is running.",
  statusRegistered: "Registered: {subject}",
  statusPaused: "Paused: {subject}",
  statusResumed: "Resumed: {subject}",
  statusRemoved: "Removed: {subject}",
  statusNoChange: "No change: {subject}",
  activity: "Recent Project Sweep activity",
  readActivity: "Load activity",
  activityEmpty: "No Project Sweep activity recorded.",
  activityFailed: "Project Sweep activity is unavailable.",
  classDependency: "Dependency directory",
  classBuild: "Build output",
  activityReclaimed: "Reclaimed {bytes} bytes",
  activityEstimated: "Estimated {bytes} bytes",
} as const;
export const sweeperRootsMessages = localized(
  "sweeperRootsMessages",
  sweeperRootsMessagesEn,
  sweeperRootsMessagesKo,
);
