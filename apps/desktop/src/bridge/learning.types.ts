// Phase 4 self-tuning wire records (contract, wave 1). Mirrors the POLICY
// keys of arc-ipc::governor, arc-ipc::meter::trend and
// arc-ipc::traffic::decision_history; the daemon is authoritative and every
// reply is validated in learning-contract.ts.

import type { DiagnosticsSwitchKey } from "@/bridge/diagnostics.types";
import type { LearnedEvidence } from "@/bridge/policy.types";
import type { CatalogueSwitchKey } from "@/bridge/switch-catalogue.types";
import type { NotificationSwitchKey } from "@/bridge/traffic-polish.types";

// Served by policy_switch_get/policy_switch_set, in SRS 15.5 order.
export type PolicySwitchKey =
  | "traffic.adaptive"
  | "traffic.foreground_priority"
  | "traffic.start_rate_control"
  | "learning.enabled"
  // Phase 4 traffic polish: the resource pressure alert switch (default ON).
  | NotificationSwitchKey
  // Phase 4 closeout: Keep Local Diagnostics (default ON).
  | DiagnosticsSwitchKey
  // Switch catalogue: the eight remaining SRS 15.5 keys (default ON).
  | CatalogueSwitchKey;
export interface PolicySwitchState {
  key: PolicySwitchKey;
  enabled: boolean;
  revision: number;
  // Absent only for the never-written default (ON) at revision 0.
  updated_at_ms?: number;
}
export interface PolicySwitchReadResult {
  switch: PolicySwitchState;
}
export interface SetPolicySwitchRequest {
  key: PolicySwitchKey;
  enabled: boolean;
  expected_revision: number;
  mutation_id: string;
}
export type PolicySwitchMutation =
  | {
      status: "COMMITTED";
      mutation_id: string;
      switch: PolicySwitchState;
      changed: boolean;
      replayed: boolean;
    }
  | {
      status: "CONFLICT";
      mutation_id: string;
      switch: PolicySwitchState;
      reason: "REVISION_CONFLICT" | "MUTATION_ID_CONFLICT";
    }
  | {
      status: "REJECTED";
      mutation_id: string;
      switch: PolicySwitchState;
      // LOGIN_ITEM_* only for startup.*: launchctl refused (REFUSED) or could
      // not run / the login item is not installed (UNAVAILABLE); the stored
      // switch is unchanged.
      reason:
        | "REVISION_EXHAUSTED"
        | "RECEIPT_CAPACITY"
        | "LOGIN_ITEM_REFUSED"
        | "LOGIN_ITEM_UNAVAILABLE";
    };

// MTR-011. Hour = 60 minute, Day = 24 hour, Week = 7 day and Month = 30 day
// buckets, UTC-aligned; a bucket without data has null values, never 0.
export type TrendRange = "hour" | "day" | "week" | "month";
export type TrendGranularity = "minute" | "hour" | "day";
export interface TrendQuery {
  range: TrendRange;
  end_ms: number;
}
export interface TrendBucket {
  start_ms: number;
  cpu_core_seconds: number | null;
  peak_rss_bytes: number | null;
  disk_write_bytes: number | null;
  job_count: number | null;
}
export interface TrendResult {
  schema_version: 1;
  query: TrendQuery;
  granularity: TrendGranularity;
  bucket_ms: number;
  start_ms: number;
  end_ms: number;
  buckets: TrendBucket[];
}

// MTR-013: every recorded decision of one job with raw reasons (existing,
// fairness, start_rate or learning) and, for learned decisions, evidence.
export interface HistoryEntry {
  index: number;
  decided_at_ms: number;
  // Raw recorded tags.
  kind: string;
  reason: string;
  evidence?: LearnedEvidence;
}
export interface ClassSettings {
  class: string;
  window: number;
  cpu_millis_estimate: number;
  memory_bytes_estimate: number;
  start_tokens_per_minute: number | null;
  start_burst: number | null;
}
export interface DecisionHistory {
  schema_version: 1;
  job_id: string;
  decisions: HistoryEntry[];
  queue_position: [number, number] | null;
  expected_schedule_ms: number | null;
  policy?: { start_rate_control: boolean; classes: ClassSettings[] };
}

// Phase 4 learning and foreground (contract wave 1). MTR-017: completed jobs
// per CPU core-hour over the meter.trend window of {range, end_ms}; zero or
// unknown core-hours is null ("no data"), never Infinity or 0.
export interface CoreHoursQuery {
  range: TrendRange;
  end_ms: number;
}
export interface JobsPerCoreHour {
  schema_version: 1;
  query: CoreHoursQuery;
  start_ms: number;
  end_ms: number;
  completed_jobs: number;
  measured_jobs: number;
  cpu_core_hours: number | null;
  jobs_per_core_hour: number | null;
}

// POL-013 / MTR-016: two separately typed sections; neither is a
// SavingsReport, and the estimate is always labelled "Estimated".
export type SplitKind = "activation" | "policy_version";
export interface SplitPoint {
  kind: SplitKind;
  at_ms: number;
  policy_version_id: number | null;
}
export type EffectMetric =
  | "prediction_error_percent"
  | "jobs_per_core_hour"
  | "pressure_events"
  | "swap_events"
  | "queue_wait_ms";
export interface EffectCell {
  value: number | null;
  sample_count: number;
}
export interface EffectRow {
  metric: EffectMetric;
  before: EffectCell;
  after: EffectCell;
}
export interface BeforeAfter {
  split: SplitPoint | null;
  active_policy_version_id: number | null;
  rolled_back_from_id: number | null;
  metrics: EffectRow[];
}
export type EstimateQuantity =
  | "queue_wait_ms"
  | "reserved_memory_bytes"
  | "reserved_cpu_millis";
export interface EstimatedValue {
  quantity: EstimateQuantity;
  static_l0: number | null;
  learned: number | null;
}
export interface EstimateInputs {
  learned_signatures: number;
  recorded_decisions: number;
  static_policy: string;
  window_start_ms: number | null;
  window_end_ms: number | null;
}
export interface SavingsEstimate {
  label: "Estimated";
  sample_count: number;
  confidence_permille: number;
  policy_version: string | null;
  inputs: EstimateInputs;
  unavailable_reason: string | null;
  values: EstimatedValue[];
}
export interface LearningEffect {
  schema_version: 1;
  before_after: BeforeAfter;
  savings_estimate: SavingsEstimate;
}
