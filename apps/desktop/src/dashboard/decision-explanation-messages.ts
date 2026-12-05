// Phase 4 Lane C (MTR-013): plain-language text of a job's recorded
// decision and its measured evidence, read from traffic_decision_history.
// The learning and fallback reasons come from policy-messages.ts.
import {
  explanationMessagesKo,
  negotiatedReasonMessagesKo,
  pressureMessagesKo,
} from "@/dashboard/decision-explanation-messages.ko";
import { localized } from "@/locale/localized-catalog";

// Raw negotiated reasons that only the decision-history read carries.
export const negotiatedReasonMessagesEn: Readonly<Record<string, string>> = {
  start_rate: "Waiting: job starts are smoothed after a burst",
  project_fair_turn: "Started on a fair turn for its project",
  vendor_fair_turn: "Started on a fair turn for its agent",
  foreground_preference: "Started first as foreground work",
  short_job_preference: "Started first as a short job",
  backfill: "Started in spare capacity",
  expected_time_backfill:
    "Started early: expected to finish before the next waiting job could start",
  aged_turn: "Started after waiting its turn",
  // Phase 4 traffic polish raw gate reasons (GateReason decisions).
  disk_io_pressure: "Waiting for disk activity to settle",
  resource_conflict: "Waiting for an exclusive resource held by another job",
  coalesced: "Joined an identical command that was already running",
  superseded: "Cancelled: a newer identical command replaced it",
};
export const negotiatedReasonMessages = localized(
  "negotiatedReasonMessages",
  negotiatedReasonMessagesEn,
  negotiatedReasonMessagesKo,
);

export const explanationMessagesEn = {
  heading: "Why this decision",
  details: "Measured evidence",
  recorded: "Recorded decision",
  learnedSuffix: "learned, {count} samples",
  learnedSuffixOne: "learned, 1 sample",
  safeDefaults: "Using safe defaults",
  pressureCause: "memory reading {pressure}",
  unknown: "Unknown",
  none: "None",
  learned: "Learned",
  default: "Default",
  memoryEstimate: "Memory estimate (average)",
  memoryP95: "Memory estimate (P95)",
  cpuEstimate: "CPU estimate (millicores)",
  memoryReservation: "Memory reservation (before → after)",
  cpuReservation: "CPU reservation, millicores (before → after)",
  window: "Execution window (before → after)",
  windowReason: "Window reason",
  windowUnchanged: "Unchanged",
  windowShrunk:
    "Waiting for a slot after the execution window was reduced from {before} to {after}",
  windowReduced: "The window was reduced",
  windowIncreased: "The window was increased",
  windowDefault: "Using the default window",
  windowFallback: "Using the default window. {cause}.",
  confidence: "Confidence",
  samples: "Samples",
  fallback: "Fallback reason",
  pressure: "Memory pressure",
  policyVersion: "Learning policy version",
  noEvidence: "No learned evidence was recorded for this decision.",
  // Phase 4 learning and foreground evidence labels (final text).
  expectedCompletion: "Expected to finish",
  waitingStart: "Next waiting job could start",
  estimateBasis: "Duration estimate",
  headroom: "Room kept for foreground work (before → after)",
  foregroundWait: "Foreground wait (recorded)",
  explorationBudget: "Exploration budget (before → after)",
  policyVersionChange: "Learned policy version (before → after)",
  hostProfile: "This Mac",
  learnedHostProfile: "Learned on",
  hostProfileValue: "{cores} cores, {memory} memory",
  rebuildCost: "Rebuild cost (CPU, time)",
  unavailable: "The decision history could not be read.",
} as const;
export const explanationMessages = localized(
  "explanationMessages",
  explanationMessagesEn,
  explanationMessagesKo,
);

export const pressureMessagesEn = {
  normal: "Normal",
  warning: "Warning",
  critical: "Critical",
} as const;
export const pressureMessages = localized(
  "pressureMessages",
  pressureMessagesEn,
  pressureMessagesKo,
);
