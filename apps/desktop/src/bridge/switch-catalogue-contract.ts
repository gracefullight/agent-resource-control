// Switch catalogue reply validation. Mirrors
// arc-ipc::sweep::cleanup_summary::decode_result and
// arc-ipc::meter::measurement::decode_result, and the eight keys of
// arc-ipc::governor::switch_catalogue.

import { SWEEP_KINDS } from "@/bridge/sweep-contract";
import type {
  BytesBasis,
  CatalogueSwitchKey,
  CleanupKindCount,
  CleanupSummaries,
  CleanupSummary,
  MeterMeasurement,
} from "@/bridge/switch-catalogue.types";

const record = (v: unknown): v is Record<string, unknown> =>
  v !== null && typeof v === "object" && !Array.isArray(v);
const count = (v: unknown, min = 0): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= min;
function exact(v: Record<string, unknown>, keys: readonly string[]): boolean {
  const all = Object.keys(v);
  return all.length === keys.length && keys.every((k) => Object.hasOwn(v, k));
}
const wireBytes = (v: unknown) => new TextEncoder().encode(JSON.stringify(v));

// SRS 15.5 order.
export const CATALOGUE_SWITCH_KEYS: readonly CatalogueSwitchKey[] = [
  "meter.enabled",
  "traffic.enabled",
  "traffic.detect_build",
  "traffic.detect_test",
  "traffic.detect_lint",
  "startup.daemon",
  "startup.desktop",
  "notifications.cleanup",
];
export function isCatalogueSwitchKey(v: unknown): v is CatalogueSwitchKey {
  return (
    typeof v === "string" && (CATALOGUE_SWITCH_KEYS as string[]).includes(v)
  );
}

export const MAX_CLEANUP_SUMMARIES = 20;
export const MAX_CLEANUP_SUMMARY_BYTES = 16384;
export const MAX_MEASUREMENT_BYTES = 512;

const BYTES_BASES: readonly BytesBasis[] = ["measured", "estimate"];

function isKindCount(v: unknown): v is CleanupKindCount {
  return (
    record(v) &&
    exact(v, ["kind", "deleted"]) &&
    (SWEEP_KINDS as readonly unknown[]).includes(v.kind) &&
    count(v.deleted, 1)
  );
}
export function isCleanupSummary(v: unknown): v is CleanupSummary {
  if (
    !record(v) ||
    !exact(v, [
      "id",
      "recorded_at_ms",
      "counts",
      "reclaimed_bytes",
      "bytes_basis",
    ])
  )
    return false;
  const counts = v.counts;
  if (
    !count(v.id, 1) ||
    !count(v.recorded_at_ms) ||
    !count(v.reclaimed_bytes) ||
    !(BYTES_BASES as readonly unknown[]).includes(v.bytes_basis) ||
    !Array.isArray(counts) ||
    counts.length === 0 ||
    !counts.every(isKindCount)
  )
    return false;
  // Kinds strictly in SweepKind order, so none repeats.
  const order = (counts as CleanupKindCount[]).map((c) =>
    SWEEP_KINDS.indexOf(c.kind),
  );
  return order.every((at, i) => i === 0 || (order[i - 1] ?? 0) < at);
}
export function isCleanupSummaries(v: unknown): v is CleanupSummaries {
  if (!record(v) || !exact(v, ["schema_version", "enabled", "summaries"]))
    return false;
  if (v.schema_version !== 1 || typeof v.enabled !== "boolean") return false;
  const summaries = v.summaries;
  if (
    !Array.isArray(summaries) ||
    summaries.length > MAX_CLEANUP_SUMMARIES ||
    !summaries.every(isCleanupSummary) ||
    wireBytes(v).length > MAX_CLEANUP_SUMMARY_BYTES
  )
    return false;
  // Newest first: strictly descending (recorded_at_ms, id).
  const list = summaries as CleanupSummary[];
  return list.every((s, i) => {
    const prior = list[i - 1];
    return (
      prior === undefined ||
      prior.recorded_at_ms > s.recorded_at_ms ||
      (prior.recorded_at_ms === s.recorded_at_ms && prior.id > s.id)
    );
  });
}

// On carries no pause time; Off carries the time it was turned off.
export function isMeterMeasurement(v: unknown): v is MeterMeasurement {
  if (!record(v) || !exact(v, ["schema_version", "enabled", "paused_since_ms"]))
    return false;
  if (
    v.schema_version !== 1 ||
    typeof v.enabled !== "boolean" ||
    wireBytes(v).length > MAX_MEASUREMENT_BYTES
  )
    return false;
  return v.enabled ? v.paused_since_ms === null : count(v.paused_since_ms);
}
