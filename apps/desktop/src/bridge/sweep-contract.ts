// Structural decoders for the Phase 3 sweep records (contract, wave 1).
// A reply is accepted only when it matches its request.
import type {
  ActivityEntry,
  DockerStatus,
  HistoryRequest,
  HistoryResult,
  RootEntry,
  RootsRequest,
  RootsResult,
  RunResult,
  SetSweepSwitchRequest,
  SweepKind,
  SweepSwitchKey,
  SweepSwitchMutation,
  SweepSwitchReadResult,
  SweepSwitchState,
  TelemetryStatus,
} from "@/bridge/sweep.types";

export const SWEEP_SWITCH_KEYS = [
  "sweeper.enabled",
  "sweeper.scan_only",
  "sweeper.project_roots",
  "sweeper.build_artifacts",
  "sweeper.dependency_dirs",
  "sweeper.docker",
  "sweeper.docker_named_volumes",
  "telemetry.enabled",
  "sweeper.worktrees",
  "sweeper.browsers",
  "sweeper.processes",
  "sweeper.conversations",
  "sweeper.cache",
  "sweeper.shared_cache",
  "sweeper.disk_pressure",
] as const satisfies readonly SweepSwitchKey[];
export const SWEEP_KINDS = [
  "project",
  "docker",
  "worktree",
  "browser",
  "process",
  "conversation",
  "cache",
] as const satisfies readonly SweepKind[];
const DEFAULT_OFF: readonly SweepSwitchKey[] = [
  "sweeper.scan_only",
  "sweeper.project_roots",
  "sweeper.dependency_dirs",
  "sweeper.docker_named_volumes",
  "sweeper.shared_cache",
];
const GC_STATES = [
  "DISCOVERED",
  "ELIGIBLE",
  "CLAIMED",
  "REVALIDATED",
  "DELETING",
  "VERIFIED",
  "FAILED",
] as const;
const REASONS = [
  "not_configured",
  "not_found",
  "remote_context",
  "permission_denied",
  "incompatible",
  "not_checked",
] as const;

type Obj = Record<string, unknown>;
const record = (v: unknown): v is Obj =>
  v !== null && typeof v === "object" && !Array.isArray(v);
const count = (v: unknown): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const optCount = (v: unknown) => v === undefined || count(v);
const text = (v: unknown): v is string => typeof v === "string";
const optText = (v: unknown) => v === undefined || text(v);
const oneOf = <T extends readonly string[]>(
  v: unknown,
  xs: T,
): v is T[number] => typeof v === "string" && xs.includes(v);
function keys(v: Obj, required: string[], optional: string[] = []) {
  return (
    required.every((k) => Object.hasOwn(v, k)) &&
    Object.keys(v).every((k) => required.includes(k) || optional.includes(k))
  );
}

export function isSweepSwitchKey(v: unknown): v is SweepSwitchKey {
  return oneOf(v, SWEEP_SWITCH_KEYS);
}
export function isSweepSwitchState(v: unknown): v is SweepSwitchState {
  if (!record(v) || !keys(v, ["key", "enabled", "revision"], ["updated_at_ms"]))
    return false;
  if (!isSweepSwitchKey(v.key) || typeof v.enabled !== "boolean") return false;
  if (!count(v.revision)) return false;
  // Absent only for the never-written default at revision 0.
  return v.updated_at_ms === undefined
    ? v.revision === 0 && v.enabled === !DEFAULT_OFF.includes(v.key)
    : count(v.updated_at_ms);
}
export function isSweepSwitchReadResult(
  v: unknown,
  key: SweepSwitchKey,
): v is SweepSwitchReadResult {
  return (
    record(v) &&
    keys(v, ["switch"]) &&
    isSweepSwitchState(v.switch) &&
    v.switch.key === key
  );
}
export function isSetSweepSwitchRequest(
  v: unknown,
): v is SetSweepSwitchRequest {
  return (
    record(v) &&
    keys(v, ["key", "enabled", "expected_revision", "mutation_id"]) &&
    isSweepSwitchKey(v.key) &&
    v.key !== "sweeper.project_roots" &&
    typeof v.enabled === "boolean" &&
    count(v.expected_revision) &&
    text(v.mutation_id) &&
    v.mutation_id === `${v.expected_revision}-${v.mutation_id.split("-")[1]}` &&
    /^[0-9a-f]{32}$/.test(v.mutation_id.split("-")[1] ?? "")
  );
}
export function isSweepSwitchMutation(
  v: unknown,
  request: SetSweepSwitchRequest,
): v is SweepSwitchMutation {
  if (!record(v) || v.mutation_id !== request.mutation_id) return false;
  if (!isSweepSwitchState(v.switch) || v.switch.key !== request.key)
    return false;
  if (v.status === "COMMITTED")
    return (
      keys(v, ["status", "mutation_id", "switch", "changed", "replayed"]) &&
      typeof v.changed === "boolean" &&
      typeof v.replayed === "boolean" &&
      v.switch.enabled === request.enabled &&
      v.switch.revision === request.expected_revision + (v.changed ? 1 : 0)
    );
  // Each refusal status carries only its own reasons, so the cause shown
  // next to a switch is always the daemon's real one.
  const reasons =
    v.status === "CONFLICT"
      ? (["REVISION_CONFLICT", "MUTATION_ID_CONFLICT"] as const)
      : v.status === "REJECTED"
        ? (["REVISION_EXHAUSTED", "RECEIPT_CAPACITY"] as const)
        : null;
  return (
    reasons !== null &&
    keys(v, ["status", "mutation_id", "switch", "reason"]) &&
    oneOf(v.reason, reasons)
  );
}

export function isRootsRequest(v: unknown): v is RootsRequest {
  if (!record(v)) return false;
  if (v.action === "list") return keys(v, ["action"]);
  return (
    oneOf(v.action, ["add", "remove", "pause", "resume"] as const) &&
    keys(v, ["action", "path"]) &&
    text(v.path) &&
    v.path.startsWith("/") &&
    v.path.length <= 4096
  );
}
function isRootEntry(v: unknown): v is RootEntry {
  return (
    record(v) &&
    keys(
      v,
      ["path", "state", "registered_at_ms"],
      [
        "last_scan_at_ms",
        "next_scan_at_ms",
        "candidate_count",
        "protected_count",
        "top_protection_reason",
        "reclaimed_bytes",
      ],
    ) &&
    text(v.path) &&
    oneOf(v.state, ["active", "paused"] as const) &&
    count(v.registered_at_ms) &&
    optCount(v.last_scan_at_ms) &&
    optCount(v.next_scan_at_ms) &&
    optCount(v.candidate_count) &&
    optCount(v.protected_count) &&
    optText(v.top_protection_reason) &&
    optCount(v.reclaimed_bytes)
  );
}
export function isRootsResult(v: unknown): v is RootsResult {
  return (
    record(v) &&
    keys(v, ["roots", "project_roots_enabled", "changed"]) &&
    Array.isArray(v.roots) &&
    v.roots.every(isRootEntry) &&
    typeof v.project_roots_enabled === "boolean" &&
    typeof v.changed === "boolean"
  );
}
export function isRunResult(v: unknown): v is RunResult {
  return (
    record(v) &&
    keys(
      v,
      [
        "repositories",
        "candidates",
        "protected",
        "deleted",
        "failed",
        "reclaimed_bytes",
        "scan_only",
      ],
      ["gate"],
    ) &&
    [
      v.repositories,
      v.candidates,
      v.protected,
      v.deleted,
      v.failed,
      v.reclaimed_bytes,
    ].every(count) &&
    typeof v.scan_only === "boolean" &&
    optText(v.gate)
  );
}
function isActivityEntry(v: unknown): v is ActivityEntry {
  return (
    record(v) &&
    keys(
      v,
      [
        "kind",
        "resource_type",
        "catalogue_class",
        "masked_path",
        "state",
        "last_activity_evidence",
        "estimated",
        "attempt_count",
        "updated_at_ms",
      ],
      [
        "protection_reason",
        "error_code",
        "last_activity_at_ms",
        "estimated_bytes",
        "reclaimed_bytes",
      ],
    ) &&
    oneOf(v.kind, SWEEP_KINDS) &&
    [v.resource_type, v.catalogue_class, v.masked_path].every(text) &&
    oneOf(v.state, GC_STATES) &&
    text(v.last_activity_evidence) &&
    typeof v.estimated === "boolean" &&
    count(v.attempt_count) &&
    count(v.updated_at_ms) &&
    optText(v.protection_reason) &&
    optText(v.error_code) &&
    [v.last_activity_at_ms, v.estimated_bytes, v.reclaimed_bytes].every(
      optCount,
    )
  );
}
export function isHistoryResult(
  v: unknown,
  request: HistoryRequest,
): v is HistoryResult {
  return (
    record(v) &&
    keys(v, ["entries"]) &&
    Array.isArray(v.entries) &&
    v.entries.length <= (request.limit ?? 50) &&
    v.entries.every(
      (e) =>
        isActivityEntry(e) &&
        (request.kind === undefined || e.kind === request.kind),
    )
  );
}
export function isDockerStatus(v: unknown): v is DockerStatus {
  return (
    record(v) &&
    keys(
      v,
      ["available", "switch_enabled", "named_volumes_enabled"],
      ["reason", "message", "last_checked_at_ms", "next_check_at_ms"],
    ) &&
    typeof v.available === "boolean" &&
    typeof v.switch_enabled === "boolean" &&
    typeof v.named_volumes_enabled === "boolean" &&
    (v.available
      ? v.reason === undefined && v.message === undefined
      : oneOf(v.reason, REASONS) && text(v.message)) &&
    optCount(v.last_checked_at_ms) &&
    optCount(v.next_check_at_ms)
  );
}
export function isTelemetryStatus(v: unknown): v is TelemetryStatus {
  return (
    record(v) &&
    keys(v, ["enabled", "endpoint_configured", "queued_events"]) &&
    typeof v.enabled === "boolean" &&
    typeof v.endpoint_configured === "boolean" &&
    count(v.queued_events)
  );
}
