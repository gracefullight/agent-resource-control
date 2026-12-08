// Phase 4 self-tuning reply validation (contract, wave 1).

import { isDiagnosticsSwitchKey } from "@/bridge/diagnostics-contract";
import type {
  DecisionHistory,
  PolicySwitchKey,
  PolicySwitchMutation,
  PolicySwitchReadResult,
  PolicySwitchState,
  SetPolicySwitchRequest,
  TrendQuery,
  TrendRange,
  TrendResult,
} from "@/bridge/learning.types";
import { isLearnedEvidence } from "@/bridge/policy-contract";
import { isCatalogueSwitchKey } from "@/bridge/switch-catalogue-contract";
import { isNotificationSwitchKey } from "@/bridge/traffic-polish-contract";

const record = (v: unknown): v is Record<string, unknown> =>
  v !== null && typeof v === "object" && !Array.isArray(v);
const count = (v: unknown, min = 0): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= min;
const nullableCount = (v: unknown) => v === null || count(v);
function keys(
  v: Record<string, unknown>,
  required: readonly string[],
  optional: readonly string[] = [],
): boolean {
  const all = Object.keys(v);
  return (
    required.every((k) => Object.hasOwn(v, k)) &&
    all.every((k) => required.includes(k) || optional.includes(k))
  );
}

export const POLICY_SWITCH_KEYS: readonly PolicySwitchKey[] = [
  "traffic.adaptive",
  "traffic.foreground_priority",
  "traffic.start_rate_control",
  "learning.enabled",
];
// policy_switch_get/policy_switch_set also serve notifications.critical_pressure,
// diagnostics.local and the eight switch catalogue keys (default ON like every
// POLICY key); none of them is one of the POLICY keys itself.
export function isPolicySwitchKey(v: unknown): v is PolicySwitchKey {
  return (
    (typeof v === "string" && (POLICY_SWITCH_KEYS as string[]).includes(v)) ||
    isNotificationSwitchKey(v) ||
    isDiagnosticsSwitchKey(v) ||
    isCatalogueSwitchKey(v)
  );
}
// Every POLICY key defaults ON (SRS 15.5).
export function isPolicySwitchState(v: unknown): v is PolicySwitchState {
  if (!record(v) || !keys(v, ["key", "enabled", "revision"], ["updated_at_ms"]))
    return false;
  if (!isPolicySwitchKey(v.key) || typeof v.enabled !== "boolean") return false;
  if (!count(v.revision)) return false;
  return v.updated_at_ms === undefined
    ? v.revision === 0 && v.enabled
    : count(v.updated_at_ms);
}
export function isPolicySwitchReadResult(
  v: unknown,
  key: PolicySwitchKey,
): v is PolicySwitchReadResult {
  return (
    record(v) &&
    keys(v, ["switch"]) &&
    isPolicySwitchState(v.switch) &&
    v.switch.key === key
  );
}
export function isSetPolicySwitchRequest(
  v: unknown,
): v is SetPolicySwitchRequest {
  if (
    !record(v) ||
    !keys(v, ["key", "enabled", "expected_revision", "mutation_id"]) ||
    !isPolicySwitchKey(v.key) ||
    typeof v.enabled !== "boolean" ||
    !count(v.expected_revision) ||
    typeof v.mutation_id !== "string"
  )
    return false;
  const [base, nonce, ...rest] = v.mutation_id.split("-");
  return (
    rest.length === 0 &&
    base === String(v.expected_revision) &&
    /^[0-9a-f]{32}$/.test(nonce ?? "")
  );
}
export function isPolicySwitchMutation(
  v: unknown,
  request: SetPolicySwitchRequest,
): v is PolicySwitchMutation {
  if (!record(v) || v.mutation_id !== request.mutation_id) return false;
  if (!isPolicySwitchState(v.switch) || v.switch.key !== request.key)
    return false;
  if (v.status === "COMMITTED")
    return (
      keys(v, ["status", "mutation_id", "switch", "changed", "replayed"]) &&
      typeof v.changed === "boolean" &&
      typeof v.replayed === "boolean" &&
      v.switch.enabled === request.enabled &&
      v.switch.revision === request.expected_revision + (v.changed ? 1 : 0)
    );
  const reasons =
    v.status === "CONFLICT"
      ? ["REVISION_CONFLICT", "MUTATION_ID_CONFLICT"]
      : v.status === "REJECTED"
        ? [
            "REVISION_EXHAUSTED",
            "RECEIPT_CAPACITY",
            "LOGIN_ITEM_REFUSED",
            "LOGIN_ITEM_UNAVAILABLE",
          ]
        : null;
  return (
    reasons !== null &&
    keys(v, ["status", "mutation_id", "switch", "reason"]) &&
    typeof v.reason === "string" &&
    reasons.includes(v.reason)
  );
}

const MINUTE_MS = 60_000;
export const TREND_RANGES: Readonly<
  Record<
    TrendRange,
    { granularity: TrendResult["granularity"]; bucketMs: number; count: number }
  >
> = {
  hour: { granularity: "minute", bucketMs: MINUTE_MS, count: 60 },
  day: { granularity: "hour", bucketMs: 60 * MINUTE_MS, count: 24 },
  week: { granularity: "day", bucketMs: 24 * 60 * MINUTE_MS, count: 7 },
  month: { granularity: "day", bucketMs: 24 * 60 * MINUTE_MS, count: 30 },
};
// The frozen window of a query: end_ms rounded up to a bucket boundary.
export function trendWindow(
  query: TrendQuery,
): { start_ms: number; end_ms: number } | null {
  const range = TREND_RANGES[query.range];
  if (!range || !count(query.end_ms)) return null;
  const end = Math.ceil(query.end_ms / range.bucketMs) * range.bucketMs;
  const start = end - range.count * range.bucketMs;
  return start >= 0 && Number.isSafeInteger(end)
    ? { start_ms: start, end_ms: end }
    : null;
}
export function isTrendResult(v: unknown, query: TrendQuery): v is TrendResult {
  const window = trendWindow(query);
  const range = TREND_RANGES[query.range];
  if (!window || !range || !record(v)) return false;
  if (
    !keys(v, [
      "schema_version",
      "query",
      "granularity",
      "bucket_ms",
      "start_ms",
      "end_ms",
      "buckets",
    ]) ||
    v.schema_version !== 1 ||
    !record(v.query) ||
    v.query.range !== query.range ||
    v.query.end_ms !== query.end_ms ||
    v.granularity !== range.granularity ||
    v.bucket_ms !== range.bucketMs ||
    v.start_ms !== window.start_ms ||
    v.end_ms !== window.end_ms ||
    !Array.isArray(v.buckets) ||
    v.buckets.length !== range.count
  )
    return false;
  return v.buckets.every(
    (b, i) =>
      record(b) &&
      keys(b, [
        "start_ms",
        "cpu_core_seconds",
        "peak_rss_bytes",
        "disk_write_bytes",
        "job_count",
      ]) &&
      b.start_ms === window.start_ms + i * range.bucketMs &&
      (b.cpu_core_seconds === null ||
        (typeof b.cpu_core_seconds === "number" &&
          Number.isFinite(b.cpu_core_seconds) &&
          b.cpu_core_seconds >= 0)) &&
      [b.peak_rss_bytes, b.disk_write_bytes, b.job_count].every(nullableCount),
  );
}

export function isDecisionHistory(
  v: unknown,
  jobId: string,
): v is DecisionHistory {
  if (
    !record(v) ||
    !keys(
      v,
      [
        "schema_version",
        "job_id",
        "decisions",
        "queue_position",
        "expected_schedule_ms",
      ],
      ["policy"],
    ) ||
    v.schema_version !== 1 ||
    v.job_id !== jobId ||
    !Array.isArray(v.decisions) ||
    !nullableCount(v.expected_schedule_ms) ||
    !(
      v.queue_position === null ||
      (Array.isArray(v.queue_position) &&
        v.queue_position.length === 2 &&
        v.queue_position.every((n) => count(n)))
    )
  )
    return false;
  return v.decisions.every(
    (d) =>
      record(d) &&
      keys(d, ["index", "decided_at_ms", "kind", "reason"], ["evidence"]) &&
      count(d.index, 1) &&
      count(d.decided_at_ms) &&
      typeof d.kind === "string" &&
      typeof d.reason === "string" &&
      (d.evidence === undefined || isLearnedEvidence(d.evidence)),
  );
}
