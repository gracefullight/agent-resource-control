// notifications.cleanup (SRS 15.4 L2120, SRS 15.5 L2153): the in-app summary
// of the newest cleanup that deleted something. Counts are per kind; the
// reclaimed size says whether it was measured or is an estimate.
import { cleanupSummaryMessagesKo } from "@/dashboard/cleanup-summary-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const cleanupSummaryMessagesEn = {
  label: "Cleanup summary",
  cleaned: "Cleaned up at {time}: {counts} · {size}",
  separator: ", ",
  measured: "{size} reclaimed",
  estimate: "about {size} reclaimed (estimate)",
  kind: {
    project: { one: "1 build folder", other: "{count} build folders" },
    docker: { one: "1 Docker item", other: "{count} Docker items" },
    worktree: { one: "1 worktree", other: "{count} worktrees" },
    browser: { one: "1 browser profile", other: "{count} browser profiles" },
    process: { one: "1 process", other: "{count} processes" },
    conversation: {
      one: "1 chat history",
      other: "{count} chat histories",
    },
    cache: { one: "1 cache", other: "{count} caches" },
  },
  off: "Cleanup summaries are off. Cleanup counters still update; no summary is recorded.",
} as const;
export const cleanupSummaryMessages = localized(
  "cleanupSummaryMessages",
  cleanupSummaryMessagesEn,
  cleanupSummaryMessagesKo,
);
