// Phase 4 traffic-polish wire records (contract wave 1,
// .arc-verify/phase-4-traffic-polish/contract.md). Mirrors
// arc-policy::traffic_gate::GateReason, arc-ipc::meter::pressure_alerts and
// the notifications.critical_pressure key of arc-ipc::governor; the daemon
// is authoritative and every reply is validated in traffic-polish-contract.ts.

// Additive negotiated reasons. The four decision reasons arrive raw only in
// traffic.decision_history; every other reader gets the projection
// (wait/fifo, reuse/existing_reservation, cancel/cancelled). The two audit
// kinds are audit_events payload reasons, never job decisions.
export type GateReason =
  | "disk_io_pressure"
  | "resource_conflict"
  | "coalesced"
  | "superseded"
  | "pressure_alert"
  | "stalled_connection_closed";

// Served by policy_switch_get/policy_switch_set (SRS 15.5 L2154, default ON).
export type NotificationSwitchKey = "notifications.critical_pressure";

export type AlertResource = "memory" | "disk";
export type AlertLevel = "critical";
export interface PressureAlert {
  id: number;
  resource: AlertResource;
  level: AlertLevel;
  transition_at_ms: number;
  // null while pressure is still Critical or its end is unknown.
  cleared_at_ms: number | null;
}
// meter.pressure_alerts: the committed switch and the alerts, newest first.
export interface PressureAlerts {
  schema_version: 1;
  enabled: boolean;
  alerts: PressureAlert[];
}
