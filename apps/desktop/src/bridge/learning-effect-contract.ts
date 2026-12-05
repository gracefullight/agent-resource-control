// Phase 4 learning-and-foreground reply validation (contract wave 1):
// meter.jobs_per_core_hour (MTR-017) and meter.learning_effect (POL-013,
// MTR-016). Mirrors arc-ipc::meter::{core_hours, learning_effect}. The
// estimate is a separate type from the measured SavingsReport and must carry
// the "Estimated" label; isSavingsReport never accepts it.
import type {
  CoreHoursQuery,
  EffectMetric,
  JobsPerCoreHour,
  LearningEffect,
} from "@/bridge/learning.types";
import { trendWindow } from "@/bridge/learning-contract";

const record = (v: unknown): v is Record<string, unknown> =>
  v !== null && typeof v === "object" && !Array.isArray(v);
const count = (v: unknown, min = 0): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= min;
const finite = (v: unknown): v is number =>
  typeof v === "number" && Number.isFinite(v);
const nullableFinite = (v: unknown) => v === null || finite(v);
const nullableCount = (v: unknown) => v === null || count(v);
const label = (v: unknown) =>
  typeof v === "string" && v.length >= 1 && v.length <= 64;
function exact(v: Record<string, unknown>, keys: readonly string[]): boolean {
  const all = Object.keys(v);
  return all.length === keys.length && keys.every((k) => Object.hasOwn(v, k));
}

export const EFFECT_METRICS: readonly EffectMetric[] = [
  "prediction_error_percent",
  "jobs_per_core_hour",
  "pressure_events",
  "swap_events",
  "queue_wait_ms",
];
const ESTIMATE_QUANTITIES = [
  "queue_wait_ms",
  "reserved_memory_bytes",
  "reserved_cpu_millis",
];

export function isCoreHoursQuery(v: unknown): v is CoreHoursQuery {
  return (
    record(v) &&
    exact(v, ["range", "end_ms"]) &&
    trendWindow(v as unknown as CoreHoursQuery) !== null
  );
}

// Zero or unknown core-hours is null; a ratio is measured_jobs / core-hours.
export function isJobsPerCoreHour(
  v: unknown,
  query: CoreHoursQuery,
): v is JobsPerCoreHour {
  const window = trendWindow(query);
  if (
    !window ||
    !record(v) ||
    !exact(v, [
      "schema_version",
      "query",
      "start_ms",
      "end_ms",
      "completed_jobs",
      "measured_jobs",
      "cpu_core_hours",
      "jobs_per_core_hour",
    ]) ||
    v.schema_version !== 1 ||
    !record(v.query) ||
    v.query.range !== query.range ||
    v.query.end_ms !== query.end_ms ||
    v.start_ms !== window.start_ms ||
    v.end_ms !== window.end_ms ||
    !count(v.completed_jobs) ||
    !count(v.measured_jobs) ||
    v.measured_jobs > v.completed_jobs
  )
    return false;
  const hours = v.cpu_core_hours;
  const ratio = v.jobs_per_core_hour;
  if (hours !== null && (!finite(hours) || hours < 0)) return false;
  if (ratio === null)
    return hours === null || hours === 0 || v.measured_jobs === 0;
  if (!finite(ratio) || ratio < 0 || hours === null || hours <= 0) return false;
  const expected = v.measured_jobs / hours;
  return Math.abs(ratio - expected) <= Math.abs(expected) * 1e-9;
}

function isCell(v: unknown): boolean {
  return (
    record(v) &&
    exact(v, ["value", "sample_count"]) &&
    nullableFinite(v.value) &&
    count(v.sample_count) &&
    (v.value === null || v.sample_count > 0)
  );
}

export function isLearningEffect(v: unknown): v is LearningEffect {
  if (
    !record(v) ||
    !exact(v, ["schema_version", "before_after", "savings_estimate"]) ||
    v.schema_version !== 1
  )
    return false;
  const ba = v.before_after;
  if (
    !record(ba) ||
    !exact(ba, [
      "split",
      "active_policy_version_id",
      "rolled_back_from_id",
      "metrics",
    ]) ||
    !nullableCount(ba.active_policy_version_id) ||
    !nullableCount(ba.rolled_back_from_id) ||
    !Array.isArray(ba.metrics) ||
    ba.metrics.length !== EFFECT_METRICS.length ||
    !ba.metrics.every(
      (row, i) =>
        record(row) &&
        exact(row, ["metric", "before", "after"]) &&
        row.metric === EFFECT_METRICS[i] &&
        isCell(row.before) &&
        isCell(row.after),
    )
  )
    return false;
  const split = ba.split;
  if (
    split !== null &&
    !(
      record(split) &&
      exact(split, ["kind", "at_ms", "policy_version_id"]) &&
      (split.kind === "activation" || split.kind === "policy_version") &&
      count(split.at_ms) &&
      (split.kind === "policy_version"
        ? count(split.policy_version_id)
        : split.policy_version_id === null)
    )
  )
    return false;
  const e = v.savings_estimate;
  if (
    !record(e) ||
    !exact(e, [
      "label",
      "sample_count",
      "confidence_permille",
      "policy_version",
      "inputs",
      "unavailable_reason",
      "values",
    ]) ||
    e.label !== "Estimated" ||
    !count(e.sample_count) ||
    !count(e.confidence_permille) ||
    e.confidence_permille > 1000 ||
    !(e.policy_version === null || label(e.policy_version)) ||
    !(e.unavailable_reason === null || label(e.unavailable_reason))
  )
    return false;
  const inputs = e.inputs;
  if (
    !record(inputs) ||
    !exact(inputs, [
      "learned_signatures",
      "recorded_decisions",
      "static_policy",
      "window_start_ms",
      "window_end_ms",
    ]) ||
    !count(inputs.learned_signatures) ||
    !count(inputs.recorded_decisions) ||
    !label(inputs.static_policy) ||
    !nullableCount(inputs.window_start_ms) ||
    !nullableCount(inputs.window_end_ms)
  )
    return false;
  return (
    Array.isArray(e.values) &&
    e.values.length <= ESTIMATE_QUANTITIES.length &&
    e.values.every(
      (value) =>
        record(value) &&
        exact(value, ["quantity", "static_l0", "learned"]) &&
        ESTIMATE_QUANTITIES.includes(value.quantity as string) &&
        nullableFinite(value.static_l0) &&
        nullableFinite(value.learned) &&
        (e.unavailable_reason === null ||
          (value.static_l0 === null && value.learned === null)),
    )
  );
}
