// NFR-020: the text of the measured Savings panel. The comparison is always
// labelled Estimated and the reclaimed storage Measured; both wire labels are
// mapped here, never shown raw.
import { savingsMessagesKo } from "@/dashboard/savings-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const savingsMessagesEn = {
  unavailableConnection: "Savings unavailable on this connection.",
  heading: "Savings",
  lastKnown: "Last known result",
  performance: "Performance: {label} {percent}% ({ns} ns)",
  sample:
    "Sample: one ARC-off baseline and one ARC-on observation, same workload, declared scope and outcome.",
  model:
    "This model compares recorded runs; it does not measure a causal saving.",
  formula:
    "Formula: (ARC-off elapsed − ARC-on elapsed) / ARC-off elapsed × 100.",
  basis:
    "Basis: monotonic spawn-to-exit wall time; ARC-on includes wrapper and queue time.",
  baseline: "ARC-off baseline {id}: {elapsed} ns, {start}–{end} Unix ms.",
  observation: "ARC-on observation {id}: {elapsed} ns, {start}–{end} Unix ms.",
  managedJob: "Recorded managed job: {id}",
  workloadDigest: "Workload digest: {digest}",
  workloadRevision:
    "Workload revision: {revision} (read before and after each run)",
  scopeDigest: "Declared scope digest: {digest}",
  outcomeExit: "Outcome: exit {code}",
  outcomeSignal: "Outcome: signal {signal}",
  performanceUnavailable: "Performance: Unavailable ({reason}).",
  reclaimed:
    "Storage reclaimed: {value} ({availability}; {measured} of {eligible} recorded operations, {from}–{to} Unix ms).",
  reclaimedValue: "{label} {bytes} bytes",
  unavailable: "Unavailable",
  estimateLabels: { Estimated: "Estimated" },
  reclaimedLabels: { Measured: "Measured" },
  reclaimedAvailability: {
    complete: "complete",
    partial: "partial",
    unavailable: "unavailable",
  },
  reasons: {
    missing_baseline: "missing baseline",
    missing_observation: "missing observation",
    invalid_observation: "invalid observation",
    mode_mismatch: "mode mismatch",
    workload_mismatch: "workload mismatch",
    workload_revision_mismatch: "workload revision mismatch",
    workload_revision_unverified: "workload revision unverified",
    scope_mismatch: "scope mismatch",
    outcome_or_basis_mismatch: "outcome or basis mismatch",
  },
} as const;
export const savingsMessages = localized(
  "savingsMessages",
  savingsMessagesEn,
  savingsMessagesKo,
);
