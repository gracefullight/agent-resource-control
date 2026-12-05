// Phase 4 traffic-polish reply validation (contract wave 1). Mirrors
// arc-ipc::meter::pressure_alerts::decode_result and the frozen
// GateReason vocabulary of arc-policy::traffic_gate.
import type {
  GateReason,
  NotificationSwitchKey,
  PressureAlert,
  PressureAlerts,
} from "@/bridge/traffic-polish.types";

const record = (v: unknown): v is Record<string, unknown> =>
  v !== null && typeof v === "object" && !Array.isArray(v);
const count = (v: unknown, min = 0): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= min;
function exact(v: Record<string, unknown>, keys: readonly string[]): boolean {
  const all = Object.keys(v);
  return all.length === keys.length && keys.every((k) => Object.hasOwn(v, k));
}

export const GATE_REASONS: readonly GateReason[] = [
  "disk_io_pressure",
  "resource_conflict",
  "coalesced",
  "superseded",
  "pressure_alert",
  "stalled_connection_closed",
];
export const GATE_DECISION_REASONS: readonly GateReason[] = [
  "disk_io_pressure",
  "resource_conflict",
  "coalesced",
  "superseded",
];
export function isGateReason(v: unknown): v is GateReason {
  return typeof v === "string" && (GATE_REASONS as string[]).includes(v);
}

export const NOTIFICATION_SWITCH_KEYS: readonly NotificationSwitchKey[] = [
  "notifications.critical_pressure",
];
export function isNotificationSwitchKey(
  v: unknown,
): v is NotificationSwitchKey {
  return (
    typeof v === "string" && (NOTIFICATION_SWITCH_KEYS as string[]).includes(v)
  );
}

export const MAX_PRESSURE_ALERTS = 50;
export function isPressureAlert(v: unknown): v is PressureAlert {
  if (
    !record(v) ||
    !exact(v, ["id", "resource", "level", "transition_at_ms", "cleared_at_ms"])
  )
    return false;
  return (
    count(v.id, 1) &&
    (v.resource === "memory" || v.resource === "disk") &&
    v.level === "critical" &&
    count(v.transition_at_ms) &&
    (v.cleared_at_ms === null ||
      (count(v.cleared_at_ms) &&
        (v.cleared_at_ms as number) >= (v.transition_at_ms as number)))
  );
}
export function isPressureAlerts(v: unknown): v is PressureAlerts {
  if (!record(v) || !exact(v, ["schema_version", "enabled", "alerts"]))
    return false;
  if (v.schema_version !== 1 || typeof v.enabled !== "boolean") return false;
  const alerts = v.alerts;
  if (!Array.isArray(alerts) || alerts.length > MAX_PRESSURE_ALERTS)
    return false;
  if (!alerts.every(isPressureAlert)) return false;
  // Newest first: strictly descending (transition_at_ms, id).
  const list = alerts as PressureAlert[];
  return list.every((a, i) => {
    const prior = list[i - 1];
    return (
      prior === undefined ||
      prior.transition_at_ms > a.transition_at_ms ||
      (prior.transition_at_ms === a.transition_at_ms && prior.id > a.id)
    );
  });
}
