// NFR-020: the text of the Local resource use by vendor panel. Vendor names
// are the wire ids shown as product names; the basis and reason ids are the
// daemon's, mapped to plain text. Figures and units keep their own messages.
import { vendorResourcesMessagesKo } from "@/dashboard/vendor-resources-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const vendorResourcesMessagesEn = {
  heading: "Local resource use by vendor",
  activeSessions:
    "Active sessions: Unavailable · session state was not observed",
  unsupported: "Unavailable on this daemon",
  failed: "Vendor resource use unavailable",
  stale: "Stale",
  loading: "Loading",
  unavailable: "Unavailable",
  rangeHelp: "Jobs registered in this range (start inclusive, end exclusive):",
  from: "From",
  to: "To",
  rangeStart: "Vendor usage range start",
  rangeEnd: "Vendor usage range end",
  sumHelp:
    "CPU and writes sum canonical root jobs; nested jobs are counted without adding their usage again. Remote jobs are excluded.",
  peakHelp:
    "Sampled peak memory is the largest per-job peak, not a concurrent total.",
  remoteJobs: "Remote jobs excluded: {count}",
  noJobs: "No local jobs recorded in this range.",
  vendorJobsOne: "{name} · 1 job",
  vendorJobs: "{name} · {count} jobs",
  cpu: "CPU",
  memoryPeak: "Sampled peak memory",
  diskWrites: "Cumulative disk writes",
  coreSeconds: "{value} core·s",
  lessThanCoreSeconds: "<0.01 core·s",
  moreThanZero: "More than 0 core·s",
  atLeast: "At least {value} core·s",
  bytes: "{value} bytes",
  eligible: "{measured} of {eligible} eligible jobs",
  availability: {
    partial: "Partial · lower bound",
    complete: "Complete",
    unavailable: "Unavailable",
  },
  vendorNames: {
    "claude-code": "Claude Code",
    codex: "Codex",
    cursor: "Cursor",
    antigravity: "Antigravity",
    "grok-build": "Grok Build",
    kiro: "Kiro",
    "qwen-code": "Qwen Code",
    "deepseek-harness": "DeepSeek Harness",
    pi: "Pi",
    "command-code": "Command Code",
    opencode: "OpenCode",
    none: "No vendor attribution",
  },
  basis: {
    tree_samples: "process-tree samples",
    waited_rusage: "waited process usage",
    tree_samples_and_waited_rusage:
      "process-tree samples and waited process usage",
  },
  reasons: {
    no_eligible_jobs: "no eligible jobs",
    no_recorded_report: "no report recorded",
    not_sampled: "no samples recorded",
  },
} as const;
export const vendorResourcesMessages = localized(
  "vendorResourcesMessages",
  vendorResourcesMessagesEn,
  vendorResourcesMessagesKo,
);
