# Phase 3 sweep foundation — contract

Baseline 1d578abf (154ac9f6). sweep-foundation-engineer owns waves 1 and 3
and Lane A. docker-sweep-engineer owns Lane B, telemetry-engineer owns Lane C.
sweep-qa-reviewer owns qa.md.

## Shared contract
- Manifests: all `Cargo.toml`/`Cargo.lock` have one writer. rustls 0.23
  (ring, std, tls12), tokio-rustls 0.26, rustls-pki-types 1 in arc-daemon and
  as arc-cli dev-deps. arc-daemon uses arc-detector.
- Migration `0015_sweep_foundation.sql` (expand-only):
  - `gc_operations` gains ledger_kind, attempt_count, next_attempt_at,
    catalogue_class, masked_path, last_activity_*, estimated(_bytes) and
    protection_reason. The unique `idx_gc_ledger_resource` allows one row per
    resource; Reaper rows keep ledger_kind NULL.
  - New tables `project_roots`, `telemetry_queue` and `telemetry_install`.
  - Schema pin 14 -> 15.
- Storage: `gc_ledger` (+transitions, recovery), `sweep_switch`,
  `project_roots` (+figures), `telemetry_queue`.
- IPC `arc_ipc::sweep`: `sweep.capabilities` (sweep.v1), `sweep.roots`,
  `sweep.run {kind}`, `sweep.history`, `sweep.docker_status`,
  `telemetry.status`. Adapter roles may not mutate roots or start a run.

## Lanes
- Lane A: arc-ipc `sweep/project.rs`, storage `project_roots*`, daemon
  `sweep/project*`, arc-platform `open_files.rs`, cli `sweep/project*`, and
  `apps/desktop/src/sweeper/sweeper-roots-settings.tsx`.
- Lane B: `sweep/docker*` in arc-ipc, arc-daemon and arc-cli, and
  `docker-status-panel.tsx`. The context is classified by scheme only, with
  `arc_detector::EndpointKind`.
- Lane C: `sweep/telemetry*` in arc-ipc, arc-daemon and arc-cli,
  `telemetry_queue`, and `telemetry-first-run-panel.tsx`.

## Interfaces
- Switch keys on `policy.get_switch`/`policy.set_switch`, with defaults:

  | Key | Default |
  | --- | --- |
  | `sweeper.enabled` | ON |
  | `sweeper.scan_only` | OFF |
  | `sweeper.project_roots` | OFF; derived, so set is refused |
  | `sweeper.build_artifacts` | ON |
  | `sweeper.dependency_dirs` | OFF |
  | `sweeper.docker` | ON |
  | `sweeper.docker_named_volumes` | OFF |
  | `telemetry.enabled` | ON |

  Writes are CAS. Each change writes one `policy.changed` row. Telemetry
  OFF discards the queue in the same transaction and cancels a staged send.
- Gate: `sweep_switch::gate()` returns Allowed, GovernorOff, SweeperOff or
  ScanOnly. Every destructive ledger step reads it. Scan-only still records
  candidates and estimated bytes.
- Ledger states: DISCOVERED, ELIGIBLE, CLAIMED, REVALIDATED, DELETING,
  VERIFIED, FAILED.
  - MAX_ATTEMPTS is 5. Backoff starts at 1 h and doubles up to 7 d.
  - Audit rows are `gc.candidate.*` and `gc.delete.*`, with masked paths.
  - `recover(&dyn DeletingVerifier)` returns, per kind, IdentityChanged
    (FAILED with `path changed`, never deleted), Deleted, Resume or Failed.
- Retention schedules both sweeps. Fixture controls: `ARC_RETENTION_INTERVAL_MS`,
  `ARC_SWEEP_TICK_FILE`, `ARC_SWEEP_CLOCK_SHIFT_FILE`, `ARC_SWEEP_PRIORITY_FILE`,
  `ARC_TELEMETRY_DIAGNOSTICS`, `ARC_METER_IDLE_10S`.
- Configure `ARC_DOCKER_PATH`, `ARC_TELEMETRY_ENDPOINT`, `ARC_TELEMETRY_CA_FILE`.
- CLI: `arcctl sweep roots add|remove|pause|resume|list`, `sweep run --now [--kind]`,
  `sweep history`, `sweep docker|telemetry status`, `switch get|set`.
  Both roots clients negotiate sweep.v1 first.
- Tauri commands: `sweep_roots`, `sweep_run`, `sweep_history`,
  `sweep_docker_status`, `telemetry_status`, `sweep_switch_get` and
  `sweep_switch_set`. The WebView never sends. The first-run panel shows at
  startup until a committed acknowledgement is stored in `arc.firstRun.v1`.

## Wave-3 receipts (Actor runs, this host)
Attempt 15: 38/38 offline, `--test-threads=1`; every sweep binary under 15 s
(`sweep_contract` 4/4 0.81 s; `registered_commands sweep` 8/8 5.27 s).
- Lane A: SWP-030 item 6 is EXTERNAL: `hdiutil attach -mountpoint` and
  `mount_apfs` at the fixture path are refused, and `/Volumes` is not
  writable.
- Lane B: 24 h check on the retention scheduler; `docker build`/`run` Jobs
  count as use.
- Lane C: one `sweep_completed` per pass, one `sweep_unavailable` per
  verdict change, oldest-first cap eviction.
- Desktop: startup shows OFF and Keep with equal prominence
  (`lifecycle.test.ts`, `dashboard.test.ts`).

## Runner timing (measured)
- Attempt 15: a contended READY writer returns `RETRY` when no release is
  recorded; the CLI rechecks for up to 4 s.
- Attempt 16: Swift semantics prepares its baselines once per process
  before it takes the daemon lock; only `compare` runs under the lock.

| Binary | Before (11:14 log) | After (12:03 log) |
| --- | --- | --- |
| daemon `traffic_native_tools` | 128.30 s | 76.81 s |
| desktop `traffic_native_tools` | 94.57 s | 65.71 s |
| `cargo test --workspace` | 1214.8 s | 1098.1 s |

Receipts: runner logs `.agent-valley/integration-checks/2026-12-01T11-14-08-524Z.log`
(lines 5559-5560) and `2026-12-01T12-03-49-289Z.log` (lines 5578-5579). The earlier 95 s/88 s
figures were estimates and are withdrawn.

## Final-review repair (contract task, attempt 3)
- Lane B: a volume is anonymous only with the engine's
  `com.docker.volume.anonymous` label; an unlabelled 64-hex name is named.
  `volumes::at_swp_20_*` adds that volume and a Compose `shop` volume beside
  a running service (exact delete list).
- Lane A: `catalogue::protected_name` (`.git`, `.env*`, SQLite/DuckDB files
  and journals) protects a candidate tree (`protected project data`) and
  stops removal. Test: `contents::swp031_a_local_database_inside_a_stale_build_tree_is_never_deleted`.
- Lane C: every socket write runs under `Stage::while_live` (excluded from
  an OFF by a gate), and the post is raced against `Stage::cancelled`.
  Test: `sweep::telemetry::https::tests::off_during_a_pending_write_writes_nothing_more`
  failed with the gate and race removed.
- Rebuilt binaries, `--test-threads=1`: `sweep_docker` 6/6 9.77 s,
  `sweep_project` 8/8 11.12 s, `sweep_project_more` 8/8 7.46 s,
  `sweep_telemetry` 3/3 9.34 s, `_boundary` 2/2 1.60 s, `_producers` 3/3
  5.76 s, `sweep_docker_cadence` 3/3 7.65 s, `_jobs` 2/2 2.73 s.

## Phase 3 DoD tests
- (a) No deletion in an unregistered folder, and (b) none outside the
  catalogue: `sweep_project`
  `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`.
- (c) No named volume deleted while its switch is OFF: `sweep_docker`
  `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`.
- (d) An audit row and a reclaimed amount for every delete: the tests above
  plus `targets::at_swp_19_images_containers_exclusions_and_build_cache`.

## Wave-2 repairs integrated (attempt 17)
- Lane A (task-2): an `uncertain` roots write rereads the list
  (`dashboard.test.ts` "an add with an uncertain outcome ...", cited in
  SWP-026 item 7). Lane B (task-3): minimum Engine API 1.42; `compat::at_swp_20_*`
  uses 1.41 as the boundary (SWP-032 item 4, SWP-034 note). Lane C: no change.
- Runner log `2026-12-01T15-06-19-871Z.log` passed: 418/418 Bun, `sweep_docker` 6/6.
  `native_python_lifecycle_and_compatibility` failed once there (sync timeout,
  passed alone): first failure, recorded only.

## Follow-ups (out of scope)
- CLI-only telemetry consent.
- Deferring destructive Docker steps until first-run acknowledgement.
- Aptabase provisioning (EXTERNAL).
- Roots refusals reach the bridge as `uncertain`. A plain `Failure::Rejected`
  passthrough is unsafe: `SWEEP_WRITE_UNCERTAIN` also decodes to `Rejected`,
  so the client needs the error code first.
- A batch refused with a 4xx stays queued until the cap evicts it.
- W1: the AT-SWP-21 "no request while OFF" check has no attempt counter;
  `boundary::*` and the restart order carry the proof.
