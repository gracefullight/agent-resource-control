import type { SavingsObservation, SavingsReport } from "@/bridge/savings.types";

const basis = "monotonic_spawn_to_exit_wall_time";
const reasons = [
  "missing_baseline",
  "missing_observation",
  "invalid_observation",
  "mode_mismatch",
  "workload_mismatch",
  "workload_revision_mismatch",
  "workload_revision_unverified",
  "scope_mismatch",
  "outcome_or_basis_mismatch",
];
const integer = (v: unknown): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const exact = (v: unknown, keys: string[]): v is Record<string, unknown> =>
  v !== null &&
  typeof v === "object" &&
  !Array.isArray(v) &&
  Object.keys(v).length === keys.length &&
  keys.every((k) => Object.hasOwn(v, k));
const hex = (v: unknown, size: number): v is string =>
  typeof v === "string" && v.length === size && /^[0-9a-f]+$/.test(v);
function observation(v: unknown): v is SavingsObservation {
  if (
    !exact(v, [
      "id",
      "mode",
      "workload_digest",
      "workload_revision",
      "scope_digest",
      "started_at_ms",
      "finished_at_ms",
      "elapsed_ns",
      "outcome",
      "basis",
      "managed_job_id",
    ])
  )
    return false;
  const outcome = v.outcome;
  const validOutcome =
    (exact(outcome, ["kind", "code"]) &&
      outcome.kind === "EXITED" &&
      integer(outcome.code) &&
      outcome.code <= 255) ||
    (exact(outcome, ["kind", "signal", "core_dumped"]) &&
      outcome.kind === "SIGNALED" &&
      integer(outcome.signal) &&
      outcome.signal >= 1 &&
      outcome.signal <= 127 &&
      typeof outcome.core_dumped === "boolean");
  return (
    hex(v.id, 32) &&
    (v.mode === "off" || v.mode === "on") &&
    hex(v.workload_digest, 64) &&
    (v.workload_revision === null || hex(v.workload_revision, 64)) &&
    hex(v.scope_digest, 64) &&
    integer(v.started_at_ms) &&
    integer(v.finished_at_ms) &&
    v.started_at_ms <= v.finished_at_ms &&
    integer(v.elapsed_ns) &&
    v.elapsed_ns > 0 &&
    v.basis === basis &&
    validOutcome &&
    ((v.mode === "off" && v.managed_job_id === null) ||
      (v.mode === "on" && hex(v.managed_job_id, 32)))
  );
}
export function isSavingsReport(value: unknown): value is SavingsReport {
  if (
    !exact(value, [
      "estimate",
      "reclaimed_bytes",
      "reclaimed_label",
      "reclaimed_availability",
      "reclaimed_reason",
      "reclaimed_measured_operations",
      "reclaimed_eligible_operations",
      "reclaimed_from_ms",
      "reclaimed_to_ms",
    ])
  )
    return false;
  const e = value.estimate;
  let validEstimate = false;
  if (
    exact(e, ["availability", "reason"]) &&
    e.availability === "unavailable"
  ) {
    validEstimate = typeof e.reason === "string" && reasons.includes(e.reason);
  } else if (
    exact(e, [
      "availability",
      "label",
      "baseline",
      "observation",
      "saved_ns",
      "saved_percent",
      "model_basis",
    ]) &&
    e.availability === "available" &&
    observation(e.baseline) &&
    observation(e.observation)
  ) {
    const a = e.baseline,
      b = e.observation;
    const saved = a.elapsed_ns - b.elapsed_ns;
    const percentage = (100 * saved) / a.elapsed_ns;
    validEstimate =
      e.label === "Estimated" &&
      a.mode === "off" &&
      b.mode === "on" &&
      a.workload_digest === b.workload_digest &&
      a.workload_revision !== null &&
      a.workload_revision === b.workload_revision &&
      a.scope_digest === b.scope_digest &&
      a.outcome.kind === b.outcome.kind &&
      (a.outcome.kind === "EXITED" && b.outcome.kind === "EXITED"
        ? a.outcome.code === b.outcome.code
        : a.outcome.kind === "SIGNALED" &&
          b.outcome.kind === "SIGNALED" &&
          a.outcome.signal === b.outcome.signal &&
          a.outcome.core_dumped === b.outcome.core_dumped) &&
      e.model_basis === basis &&
      e.saved_ns === saved &&
      typeof e.saved_percent === "number" &&
      Number.isFinite(e.saved_percent) &&
      Math.abs(e.saved_percent - percentage) <=
        Math.max(1e-9, Math.abs(percentage) * Number.EPSILON * 4);
  }
  if (
    !validEstimate ||
    !integer(value.reclaimed_measured_operations) ||
    !integer(value.reclaimed_eligible_operations) ||
    value.reclaimed_measured_operations > value.reclaimed_eligible_operations ||
    !integer(value.reclaimed_from_ms) ||
    !integer(value.reclaimed_to_ms) ||
    value.reclaimed_from_ms > value.reclaimed_to_ms
  )
    return false;
  if (value.reclaimed_availability === "unavailable")
    return (
      value.reclaimed_bytes === null &&
      value.reclaimed_label === null &&
      value.reclaimed_measured_operations === 0 &&
      value.reclaimed_reason === "no_recorded_reclaim"
    );
  if (
    !integer(value.reclaimed_bytes) ||
    value.reclaimed_label !== "Measured" ||
    value.reclaimed_measured_operations === 0
  )
    return false;
  if (value.reclaimed_availability === "complete")
    return (
      value.reclaimed_measured_operations ===
        value.reclaimed_eligible_operations && value.reclaimed_reason === null
    );
  return (
    value.reclaimed_availability === "partial" &&
    value.reclaimed_measured_operations <=
      value.reclaimed_eligible_operations &&
    value.reclaimed_reason === "incomplete_records"
  );
}
