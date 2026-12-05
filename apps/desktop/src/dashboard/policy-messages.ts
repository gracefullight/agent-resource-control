import type {
  DecisionReason,
  FallbackReason,
  LearningReason,
  PolicyReason,
} from "@/bridge/policy.types";
import {
  decisionReasonMessagesKo,
  fallbackReasonMessagesKo,
  learningReasonMessagesKo,
  policyMessagesKo,
  policyReasonMessagesKo,
} from "@/dashboard/policy-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const policyMessagesEn = {
  heading: "Memory admission",
  waiting: "Waiting for memory",
  recovery:
    "Starts automatically when memory permits; other queue rules still apply.",
  held: "New memory-intensive jobs are waiting for memory.",
  l0: "Initial policy active (L0)",
  stale: "Stale policy · current admission is unconfirmed",
  unsupported: "Memory admission details are not supported by this daemon.",
  unknown: "Memory admission is unknown.",
  retained: "Last known policy retained. Current admission is unconfirmed.",
  historicalHold:
    "Last recorded decision: waiting for memory. This does not confirm a current hold.",
  details: "Policy and observation details",
};
export const policyMessages = localized(
  "policyMessages",
  policyMessagesEn,
  policyMessagesKo,
);
export const policyReasonMessagesEn: Record<PolicyReason, string> = {
  pressure_normal: "Fresh memory reading: Normal",
  pressure_warning: "Fresh memory reading: Warning",
  memory_critical: "Fresh memory reading: Critical",
  observation_missing: "Memory reading unavailable",
  observation_stale: "Memory reading stale",
  observation_failed: "Memory reading failed",
  observation_unsupported: "Memory reading not supported",
  observation_denied: "Memory reading denied",
  observation_invalid: "Memory reading invalid",
  sampler_mismatch: "Memory sampler identity mismatch",
  clock_invalid: "Memory observation clock invalid",
};
export const policyReasonMessages = localized(
  "policyReasonMessages",
  policyReasonMessagesEn,
  policyReasonMessagesKo,
);
export const decisionReasonMessagesEn: Record<DecisionReason, string> = {
  memory_pressure: "Waiting for memory",
  fifo: "Waiting for an earlier job",
  class_window: "Waiting for a class slot",
  cpu_budget: "Waiting for CPU reservation",
  memory_budget: "Waiting for memory reservation",
  admitted: "Permit granted",
  existing_reservation: "Using existing reservation",
  running: "Running job preserved",
  remote: "Remote workload bypass",
  unknown: "Unknown workload bypass",
  unsupported: "Unsupported workload bypass",
  cancelled: "Cancelled",
};
export const decisionReasonMessages = localized(
  "decisionReasonMessages",
  decisionReasonMessagesEn,
  decisionReasonMessagesKo,
);
// Phase 4 self-tuning (contract, wave 1): the raw decision-history reasons
// of learned decisions and why the static safe policy was used.
export const learningReasonMessagesEn: Record<LearningReason, string> = {
  learned_estimate: "Started with a memory estimate learned from earlier runs",
  window_shrunk:
    "Waiting for a slot because fewer of these jobs can run at once",
  window_grown: "Started in an extra slot earned by recent clean runs",
  reservation_raised:
    "Running job used more memory than expected; its reservation was raised",
  fallback_l0: "Using safe defaults",
  learning_disabled: "Learning is off; using the safe default policy",
  // Phase 4 learning and foreground (final text; no lane edits this file).
  foreground_headroom_raised:
    "More room is now kept free for your own foreground work",
  foreground_headroom_lowered:
    "Less room is now kept free for your own foreground work",
  expected_time_backfill:
    "Started early: expected to finish before the next waiting job could start",
  exploration: "Started while trying a different safe number of parallel jobs",
  budget_exhausted: "Exploration paused: budget used",
  policy_rolled_back: "Restored the previous learned policy version",
  host_profile_rescaled:
    "A learned value from a different Mac was adjusted for this Mac",
  host_profile_low_confidence:
    "A learned value from a different Mac was not used on this Mac",
  rebuild_cost_ordered:
    "Caches that take longer to rebuild are cleaned up later",
};
export const learningReasonMessages = localized(
  "learningReasonMessages",
  learningReasonMessagesEn,
  learningReasonMessagesKo,
);
export const fallbackReasonMessagesEn: Record<FallbackReason, string> = {
  under_prediction_critical:
    "A job used more memory than predicted while memory was critical",
  failure_rate_regression: "More recent jobs failed than before",
  swap_growth_regression: "Swap use grew on recent runs",
  invalid_learned_policy: "A learned value was outside the safe limits",
  foreground_wait_regression:
    "Your foreground work waited longer after a change",
};
export const fallbackReasonMessages = localized(
  "fallbackReasonMessages",
  fallbackReasonMessagesEn,
  fallbackReasonMessagesKo,
);
