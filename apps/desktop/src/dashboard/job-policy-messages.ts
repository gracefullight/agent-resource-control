// NFR-020: the labels of the selected job's policy details. The policy mode,
// pressure level, reason ids and sampler identity are the daemon's own
// values and are shown as received.
import { jobPolicyMessagesKo } from "@/dashboard/job-policy-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const jobPolicyMessagesEn = {
  retainedAvailability: "Retained observation availability",
  availability: "Observation availability",
  retainedPressure: "Retained pressure",
  pressure: "Pressure",
  observationAge: "Observation age (ms)",
  freshnessLimit: "Freshness limit (ms)",
  observedMonotonic: "Observed monotonic (ms)",
  observedUnix: "Observed Unix (ms)",
  samplerIdentity: "Sampler identity",
  sequence: "Sequence",
  unknown: "Unknown",
  jobDecision: "Job decision: {availability}",
  decisionAvailability: {
    available: "available",
    not_recorded: "not recorded",
    expired: "expired",
    not_found: "not found",
  },
  lastRecordedDecision: "Last recorded job decision: {reason}",
  lastReceivedPolicy: "Last received policy: {version} · {profile}",
  effectivePolicy: "Effective policy: {version} · {profile}",
  lastReceivedMode: "Last received mode: {mode}",
  effectiveMode: "Effective mode: {mode}",
  lastReceivedReason:
    "Last received reason: {reason} (current admission unconfirmed)",
  effectiveReason: "Effective reason: {reason}",
  recordedDecision: "Recorded job decision · {version} · Unix ms {ms}",
} as const;
export const jobPolicyMessages = localized(
  "jobPolicyMessages",
  jobPolicyMessagesEn,
  jobPolicyMessagesKo,
);
