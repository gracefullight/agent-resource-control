import type { MeterLevel, MeterSnapshot } from "@/bridge/meter.types";

export const POLICY_VERSION = "macos-memory-pressure-v1";
export const L0_PROFILE = "macos-memory-l0-v1";
export type ObservationAvailability =
  | "available"
  | "missing"
  | "stale"
  | "failed"
  | "unsupported"
  | "denied"
  | "invalid";
export interface PolicyObservation {
  availability: ObservationAvailability;
  pressure: MeterLevel | null;
  age_ms: number | null;
  stale_after_ms: number | null;
  sampler: {
    daemon_instance: MeterSnapshot["daemon_instance"];
    generation: number;
    monotonic_epoch: number;
  } | null;
  sequence: number | null;
  observed_at_ms: number | null;
  observed_monotonic_ms: number | null;
}
export type PolicyReason =
  | "pressure_normal"
  | "pressure_warning"
  | "memory_critical"
  | "observation_missing"
  | "observation_stale"
  | "observation_failed"
  | "observation_unsupported"
  | "observation_denied"
  | "observation_invalid"
  | "sampler_mismatch"
  | "clock_invalid";
export interface Resources {
  cpu_millis: number;
  memory_bytes: number;
}
export interface ClassLimits {
  window: number;
  reservation: Resources;
}
export interface EffectivePolicy {
  schema_version: 1;
  policy_version: typeof POLICY_VERSION;
  profile: typeof L0_PROFILE;
  mode: "l0" | "memory_hold";
  reason: PolicyReason;
  observation: PolicyObservation;
  limits: {
    build: ClassLimits;
    test: ClassLimits;
    lint: ClassLimits;
    budget: Resources;
  };
}
export type DecisionKind =
  | "admit"
  | "wait"
  | "reuse"
  | "preserve"
  | "bypass"
  | "cancel";
export type DecisionReason =
  | "memory_pressure"
  | "fifo"
  | "class_window"
  | "cpu_budget"
  | "memory_budget"
  | "admitted"
  | "existing_reservation"
  | "running"
  | "remote"
  | "unknown"
  | "unsupported"
  | "cancelled";
export interface RecordedDecision {
  policy_version: typeof POLICY_VERSION;
  kind: DecisionKind;
  reason: DecisionReason;
  decided_at_ms: number;
  permit_generation: number | null;
  observation: PolicyObservation;
}
export interface JobPolicyResult {
  schema_version: 1;
  job_id: string;
  effective: EffectivePolicy;
  decision_availability: "available" | "not_recorded" | "expired" | "not_found";
  last_decision: RecordedDecision | null;
}

// Phase 4 self-tuning (contract, wave 1). Learning reasons are additive and
// negotiated like the fairness reasons: every v1 policy reply above keeps
// DecisionReason (a learned grant projects to admit/admitted), so a learned
// or fallback decision never renders as Unknown there. The raw learning
// reason and its evidence arrive only in traffic.decision_history.
export const LEARNING_POLICY_VERSION = "arc-l1-learning-v1";
// The policy versions a recorded decision may carry: RecordedDecision keeps
// POLICY_VERSION; learned evidence carries LEARNING_POLICY_VERSION.
export const ACCEPTED_POLICY_VERSIONS = [
  POLICY_VERSION,
  LEARNING_POLICY_VERSION,
] as const;
export type LearningReason =
  | "learned_estimate"
  | "window_shrunk"
  | "window_grown"
  | "reservation_raised"
  | "fallback_l0"
  | "learning_disabled"
  // Phase 4 learning and foreground (contract wave 1): decision reasons
  // expected_time_backfill and exploration; the others are change reasons.
  | "foreground_headroom_raised"
  | "foreground_headroom_lowered"
  | "expected_time_backfill"
  | "exploration"
  | "budget_exhausted"
  | "policy_rolled_back"
  | "host_profile_rescaled"
  | "host_profile_low_confidence"
  | "rebuild_cost_ordered";
export type FallbackReason =
  | "under_prediction_critical"
  | "failure_rate_regression"
  | "swap_growth_regression"
  | "invalid_learned_policy"
  | "foreground_wait_regression";
export type EstimateBasis = "learned" | "static";
export interface HostProfile {
  logical_cores: number;
  memory_bytes: number;
}
// Absent values are null, never 0 (SRS 15.8).
export interface LearnedEvidence {
  policy_version: typeof LEARNING_POLICY_VERSION;
  signature: string;
  sample_count: number;
  confidence_permille: number;
  estimate_memory_bytes: number | null;
  p95_memory_bytes: number | null;
  estimate_cpu_millis: number | null;
  reservation_memory_before_bytes: number | null;
  reservation_memory_after_bytes: number | null;
  reservation_cpu_before_millis: number | null;
  reservation_cpu_after_millis: number | null;
  window_before: number | null;
  window_after: number | null;
  fallback_reason: FallbackReason | null;
  pressure: MeterLevel | null;
  // Optional learning-and-foreground fields, omitted when absent.
  headroom_before_permille?: number;
  headroom_after_permille?: number;
  foreground_wait_ms?: number;
  expected_duration_ms?: number;
  expected_completion_at_ms?: number;
  waiting_start_at_ms?: number;
  estimate_basis?: EstimateBasis;
  exploration_budget_before?: number;
  exploration_budget_after?: number;
  policy_version_before?: number;
  policy_version_after?: number;
  host_profile?: HostProfile;
  learned_host_profile?: HostProfile;
  rebuild_cost_cpu_millis?: number;
  rebuild_cost_wall_ms?: number;
}
