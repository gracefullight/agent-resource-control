import type {
  AdapterCapability,
  CapabilityStatus,
  CoverageMode,
  Scope,
  UnavailableReason,
} from "@/bridge/plugins.generated";
import { localized } from "@/locale/localized-catalog";
import {
  capabilityLabelsKo,
  enforcementLabelsKo,
  modeLabelsKo,
  pluginsMessagesKo,
  scopeLabelsKo,
  statusLabelsKo,
  unavailableLabelsKo,
} from "@/plugins/plugins-messages.ko";

// English fallback strings for the Plugins destination (SRS §15.8). The
// coverage mode reason and vendor names come from the Rust record unchanged;
// these are only labels. Capability labels never name a coverage mode, so a
// downgraded vendor never shows Rewrite or Managed (AT-PLG-04).
export const pluginsMessagesEn = {
  title: "Plugins",
  help: "Refresh reads install locations; it never changes vendor settings. A vendor's switch only pauses ARC's handling; its hook stays installed.",
  refresh: "Refresh vendors",
  checking: "Checking vendors…",
  lastChecked: "Last checked",
  neverChecked: "Not checked yet.",
  unsupported: "Unavailable on this daemon",
  failed: "Vendor catalogue unavailable",
  stale: "Showing the last checked catalogue",
  discovered: "Discovered ({count})",
  notDiscovered: "Not discovered ({count})",
  none: "None",
  coverage: "Coverage",
  install: "Install",
  noLocation: "No documented location checked",
  notInstalled: "{scope}: Not installed",
  installed: "{scope}: Installed · version {version} · {location}",
  detectionUnavailable: "{scope}: Detection unavailable · {reason}",
  unavailable: "Unavailable · {reason}",
  notObserved: "Unavailable · not observed by ARC",
  yes: "Yes",
  no: "No",
  enabled: "Enabled",
  connected: "Connected",
  localHook: "Local hook supported",
  marketplace: "Marketplace link",
  marketplaceSource: "{url} · source {source}",
  adapterVersion: "Adapter version",
  policyCoverage: "Policy coverage",
  testedVersions: "Tested host versions",
  testedRange: "{minimum} to {maximum}",
  capabilities: "Capabilities",
  eventPaths: "Event paths",
  vendorStatus: "{mode} · {reason}",
} as const;
export const pluginsMessages = localized(
  "pluginsMessages",
  pluginsMessagesEn,
  pluginsMessagesKo,
);

export const modeLabelsEn: Record<CoverageMode, string> = {
  managed: "Managed",
  rewrite: "Rewrite",
  guard: "Guard",
  observe: "Observe",
};
export const modeLabels = localized("modeLabels", modeLabelsEn, modeLabelsKo);

export const scopeLabelsEn: Record<Scope, string> = {
  global: "Global",
  user: "User",
  project: "Project",
};
export const scopeLabels = localized(
  "scopeLabels",
  scopeLabelsEn,
  scopeLabelsKo,
);

export const unavailableLabelsEn: Record<UnavailableReason, string> = {
  timeout: "version query timed out",
  unreadable_manifest: "manifest unreadable",
  version_query_failed: "version query failed",
  project_scope_not_requested: "project scope not requested",
};
export const unavailableLabels = localized(
  "unavailableLabels",
  unavailableLabelsEn,
  unavailableLabelsKo,
);

export const capabilityLabelsEn: Record<AdapterCapability, string> = {
  "session.open": "Session start",
  "session.heartbeat": "Session heartbeat",
  "session.close": "Session end",
  "tool.pre": "Before a tool runs",
  "tool.post": "After a tool runs",
  "command.rewrite": "Command replacement",
  "command.block": "Command blocking",
  "managed.exec": "ARC launcher",
  "process.owner": "Process ownership",
  "browser.owner": "Browser ownership",
  "worktree.owner": "Worktree ownership",
  "conversation.inventory": "Conversation inventory",
  "conversation.delete": "Conversation deletion",
};
export const capabilityLabels = localized(
  "capabilityLabels",
  capabilityLabelsEn,
  capabilityLabelsKo,
);

// Plain primary label; the raw §5.3 status is shown beside it as secondary.
export const statusLabelsEn: Record<CapabilityStatus, string> = {
  documented: "Documented by vendor · not implemented by ARC",
  "contract-test": "Tested by ARC (contract)",
  "runtime-smoke": "Tested by ARC (runtime smoke)",
  "integration-pass": "Tested by ARC (integration)",
  "release-eligible": "Release eligible",
};
export const statusLabels = localized(
  "statusLabels",
  statusLabelsEn,
  statusLabelsKo,
);

export const enforcementLabelsEn = {
  unsupported: "Unsupported",
  excluded: "Excluded",
} as const;
export const enforcementLabels = localized(
  "enforcementLabels",
  enforcementLabelsEn,
  enforcementLabelsKo,
);
