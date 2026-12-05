// Phase 3 sweep and usage-statistics wire records (contract, wave 1).
// Mirrors arc-ipc::sweep and the sweep keys of arc-ipc::governor; the
// daemon is authoritative and every reply is validated in sweep-contract.ts.
// The owned-resources and conversation-cache kinds ship in the same release
// as the daemon that records them; a kind is never projected onto an older
// one ("project", "docker").
export type SweepKind =
  | "project"
  | "docker"
  | "worktree"
  | "browser"
  | "process"
  | "conversation"
  | "cache";
export type GcState =
  | "DISCOVERED"
  | "ELIGIBLE"
  | "CLAIMED"
  | "REVALIDATED"
  | "DELETING"
  | "VERIFIED"
  | "FAILED";
export interface ActivityEntry {
  kind: SweepKind;
  resource_type: string;
  catalogue_class: string;
  masked_path: string;
  state: GcState;
  protection_reason?: string;
  error_code?: string;
  last_activity_at_ms?: number;
  last_activity_evidence: string;
  estimated: boolean;
  estimated_bytes?: number;
  reclaimed_bytes?: number;
  attempt_count: number;
  updated_at_ms: number;
}
export interface HistoryRequest {
  kind?: SweepKind;
  limit?: number;
}
export interface HistoryResult {
  entries: ActivityEntry[];
}
export interface RunRequest {
  kind: SweepKind;
}
export interface RunResult {
  repositories: number;
  candidates: number;
  protected: number;
  deleted: number;
  failed: number;
  reclaimed_bytes: number;
  scan_only: boolean;
  gate?: string;
}
export type RootsRequest =
  | { action: "add"; path: string }
  | { action: "remove"; path: string }
  | { action: "pause"; path: string }
  | { action: "resume"; path: string }
  | { action: "list" };
export interface RootEntry {
  path: string;
  state: "active" | "paused";
  registered_at_ms: number;
  last_scan_at_ms?: number;
  next_scan_at_ms?: number;
  // Optional per-root figures; the daemon omits them when absent or zero.
  candidate_count?: number;
  protected_count?: number;
  top_protection_reason?: string;
  reclaimed_bytes?: number;
}
export interface RootsResult {
  roots: RootEntry[];
  project_roots_enabled: boolean;
  changed: boolean;
}
export type DockerUnavailableReason =
  | "not_configured"
  | "not_found"
  | "remote_context"
  | "permission_denied"
  | "incompatible"
  | "not_checked";
export interface DockerStatus {
  available: boolean;
  reason?: DockerUnavailableReason;
  message?: string;
  switch_enabled: boolean;
  named_volumes_enabled: boolean;
  last_checked_at_ms?: number;
  next_check_at_ms?: number;
}
export interface TelemetryStatus {
  enabled: boolean;
  endpoint_configured: boolean;
  queued_events: number;
}
export type SweepSwitchKey =
  | "sweeper.enabled"
  | "sweeper.scan_only"
  | "sweeper.project_roots"
  | "sweeper.build_artifacts"
  | "sweeper.dependency_dirs"
  | "sweeper.docker"
  | "sweeper.docker_named_volumes"
  | "telemetry.enabled"
  | "sweeper.worktrees"
  | "sweeper.browsers"
  | "sweeper.processes"
  | "sweeper.conversations"
  | "sweeper.cache"
  | "sweeper.shared_cache"
  | "sweeper.disk_pressure";
export interface SweepSwitchState {
  key: SweepSwitchKey;
  enabled: boolean;
  revision: number;
  updated_at_ms?: number;
}
export interface SweepSwitchReadResult {
  switch: SweepSwitchState;
}
export interface SetSweepSwitchRequest {
  key: Exclude<SweepSwitchKey, "sweeper.project_roots">;
  enabled: boolean;
  expected_revision: number;
  mutation_id: string;
}
export type SweepSwitchMutation =
  | {
      status: "COMMITTED";
      mutation_id: string;
      switch: SweepSwitchState;
      changed: boolean;
      replayed: boolean;
    }
  | {
      status: "CONFLICT";
      mutation_id: string;
      switch: SweepSwitchState;
      reason: "REVISION_CONFLICT" | "MUTATION_ID_CONFLICT";
    }
  | {
      status: "REJECTED";
      mutation_id: string;
      switch: SweepSwitchState;
      reason: "REVISION_EXHAUSTED" | "RECEIPT_CAPACITY";
    };
