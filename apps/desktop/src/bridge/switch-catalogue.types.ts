// Switch catalogue wire records (SRS 15.5 key catalogue completion). Mirrors
// the eight catalogue keys of arc-ipc::governor::switch_catalogue and the
// arc-ipc sweep::cleanup_summary and meter::measurement records; the daemon
// is authoritative and every reply is validated in
// switch-catalogue-contract.ts.
import type { SweepKind } from "@/bridge/sweep.types";

// Served by policy_switch_get/policy_switch_set (default ON, revision 0).
// The startup.* keys may also be refused with LOGIN_ITEM_REFUSED or
// LOGIN_ITEM_UNAVAILABLE (see PolicySwitchMutation).
export type CatalogueSwitchKey =
  | "meter.enabled"
  | "traffic.enabled"
  | "traffic.detect_build"
  | "traffic.detect_test"
  | "traffic.detect_lint"
  | "startup.daemon"
  | "startup.desktop"
  | "notifications.cleanup";

export type BytesBasis = "measured" | "estimate";
export interface CleanupKindCount {
  kind: SweepKind;
  // At least 1: a kind that deleted nothing is absent.
  deleted: number;
}
export interface CleanupSummary {
  id: number;
  recorded_at_ms: number;
  // Non-empty, kinds strictly in project, docker, worktree, browser, process,
  // conversation, cache order.
  counts: CleanupKindCount[];
  reclaimed_bytes: number;
  bytes_basis: BytesBasis;
}
// sweep.cleanup_summary: the committed switch and up to 20 summaries,
// newest first.
export interface CleanupSummaries {
  schema_version: 1;
  enabled: boolean;
  summaries: CleanupSummary[];
}

// meter.measurement: whether usage recording is on and, while it is off, the
// time it was turned off.
export interface MeterMeasurement {
  schema_version: 1;
  enabled: boolean;
  paused_since_ms: number | null;
}
