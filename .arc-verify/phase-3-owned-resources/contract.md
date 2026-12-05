# Phase 3 owned resources: wave-1 seam contract

Base: HEAD 9d74a3e9, tree be7760ff. This is a seam only, with no lane behaviour. Cargo.toml and Cargo.lock are unchanged.

## Kinds (1)
- `SweepKind` gains `Worktree`, `Browser` and `Process`. `ALL` has 5 kinds; `OWNED` and `is_owned()` cover the new three (`arc-ipc/src/sweep.rs`). Readers use `COALESCE(ledger_kind, ledger_kind_ext)`.
- arc-cli `Kind` accepts `worktree|browser|process`. The help text reads: "Only this kind; every kind is scanned when omitted" (`arc-cli/src/sweep.rs`).
- Desktop: the TS `SweepKind` union and `SWEEP_KINDS` reader are widened (`sweep.types.ts`, `sweep-contract.ts`). `contracts.test.ts` checks a mixed-kind history reply that keeps its project rows. src-tauri uses the arc-ipc types directly.
- There is no projection: a new kind is never mapped onto `project` or `docker`. Only `PROTOCOL_VERSION` and `sweep.v1` are negotiated, so nothing per-kind is filtered. CLI, daemon and desktop ship in one release.

## Switches (2)
- `sweeper.worktrees`, `sweeper.browsers` and `sweeper.processes` are default ON (`GovernorSwitchKey`, `SWEEP` has 11 keys).
- They use the existing `policy.set_switch` route, with one `policy.changed` row per change (arc-storage `sweep_switch` test).
- Owned gate: `sweep/owned.rs::gate(c, kind)`.
  - Governor or `sweeper.enabled` OFF → `Closed`.
  - The kind's switch OFF or `sweeper.scan_only` ON → `RecordOnly` (record candidates and estimated size; never delete or signal).
  - Otherwise `Allowed`.
- A destructive start still takes `start_guard::begin` and its Point.

## Migration 0016 (3)
- `migrations/0016_owned_resources.sql` is expand-only:
  - `gc_operations.ledger_kind_ext` CHECK IN ('worktree','browser','process') AND `ledger_kind IS NULL`;
  - unique partial index `idx_gc_ledger_ext_resource(resource_id)`;
  - index `idx_gc_ledger_any_kind_state`;
  - table `resource_births`, joined to `resource_objects` and `resource_leases`.
- `gc_ledger.rs`, `gc_ledger/recovery.rs` and `gc_ledger/transitions.rs` read the COALESCE; the INSERT writes the kind's column.
- `observation::Scope::Owned(kind)` publishes the owned scope.
- Every 15→16 pin is updated in arc-storage and arc-daemon tests, plus `schema_step_back` UNDO 16 and the doctor text "Version 16".
- Process kind: claims its ledger row (`ledger_kind_ext='process'`) on the Reaper's existing `MANAGED_PROCESS` resource row and creates no second resource row. Reaper decisions stay the only source of `gc.process.terminated`.
- `ARC_REAPER=process` stays the fixture policy. With it unset, `sweeper.processes` controls the pass (Lane C). An inert pass makes no writer admission and no wrapper round trip.

## Birth interface (4)
- `arc-ipc/src/sweep/birth.rs` defines:
  - `BirthEvent {source, argv, cwd, exit_code, process (PID + start), uid, executable, job_id, session_key, lease_id}`;
  - `trait Recognizer {kind, interested(argv), recognize(event) -> Vec<BirthClaim>}`;
  - `interested`, `observe`;
  - wire `BirthReport` on `sweep.birth`; `BirthClaim.ownership_level` is PROVEN or ATTESTED only.
- CLI: `exec/births.rs`. `run.rs` calls `births::spawned` once after spawn and `births.exited(&status)` once after exit. This covers exec, hook-exec, the installed hook and launch. The route is fail-open.
- Daemon: `sweep_dispatch.rs` `Input::Birth` → `sweep/births.rs::ingest`. It requires peer PID == observer, a live identity, and a `job_lifecycle` observer match. It then calls `arc_storage::births::record` (resource_objects + ACTIVE lease + resource_births). Lanes read with `births::for_resource`.
- Recognizers (inert stubs): `exec/births/worktree.rs` (A), `browser.rs` (B), `process.rs` (C).

## Termination interface (5), frozen signature
`crate::reaper::terminate::request(job_id: &JobId, signal: Signal, budget: Duration) -> Outcome`
- `Outcome` is one of `Signaled | Refused(code) | Unreachable(reason) | Unconfirmed | GloballyOff | Untracked`.
- It wraps `executor::request` (wrapper-mediated, identity re-verified, start permit, Points `ReaperTerm`/`ReaperKill`) with no behaviour change. It is installed by `reaper::start`.
- Lane B terminates only through it. Lane C may change the internals.

## Shared helpers (5)
- `pub(crate)`:
  - `sweep::project::{identity, inactivity, remove}`;
  - `remove::{activity::unused, snapshot::FileId, Prepared::capture/tree_facts, remove, pending}`, the remove/vault removal path.
- `arc_platform::cwd::current_directories() -> Cwds` (`inside(root)`) on top of `footprint::native_cwd` (now `pub(crate)`).
- `start_guard::Point::{WorktreeDelete, BrowserDelete}` on `ARC_SWEEP_START_BARRIER` (`worktree-delete`, `browser-delete`).

## Metrics (6)
`MetricsResult` gains `worktree.disk.footprint_bytes`, `gc.worktree.removed`, `browser.profile.footprint_bytes` and `gc.browser.removed`.
- Each is zero-omitted on the wire and in text, so the one-field `gc.process.terminated` shape and its tests stay unchanged.
- Lane functions: `sweep/worktree.rs::{footprint_bytes, removed}` and `sweep/browser.rs::{footprint_bytes, removed}`.

## Visible text (7)
- `arc-ipc/src/sweep/owned.rs` holds `REASONS`: 'active process', 'open file', 'path changed', 'main worktree', 'locked', 'shared lease', 'owner session active', 'too recent', 'personal browser profile', 'identity changed', 'sweeper.worktrees off', 'sweeper.browsers off', 'sweeper.processes off', `ownership_unverified`.
- `empty_text(kind)`: project keeps REGISTER_HINT.
- `run_verb`: removed (worktree, browser), terminated (process), deleted (project, docker). Wire fields are unchanged.

## Dispatch (8)
- `sweep/mod.rs` (run, cadence, birth), `sweep/scan.rs` (scan, inventory scope via `has_scope`) and `sweep/metrics.rs` call `sweep/worktree.rs`, `browser.rs` and `process.rs`.
- Until a lane has a scope, a scan is `empty` and a run reports only the gate.
- Each lane runs its own `gc_ledger::recover` verifier on the first cadence tick.

## Test targets (9)
`crates/arc-cli/tests/sweep_worktrees.rs`, `sweep_browsers.rs` and `sweep_processes.rs` each hold `seam_<kind>_switch_round_trips_with_one_policy_changed_row_per_change`: default ON at revision 0, OFF/no-op/ON gives exactly 2 audit rows, and `sweep scan --kind` gives one line. Measured: 1.5 s, 0.6 s, 0.5 s.

## Call sites (remaining lines of 500)
- run.rs 499 (1)
- usage_fields.rs 245, event_key.rs 64: `scoped` is now `pub(super)`
- exec.rs 40
- sweep_dispatch.rs 269
- sweep/mod.rs 184
- scan.rs 384 (116)
- reaper.rs 407 (93)
- start_guard.rs 383
- gc_ledger.rs 466 (34)
- observation.rs 451
- arc-cli sweep.rs 388 (112)
- Not touched: connection.rs 473, process_attribution.rs 498, lifecycle.rs 499, execution.rs 493, traffic.rs 500.

## Owners
Wave 2:
- **Lane A:**
  - `arc-daemon/src/sweep/worktree.rs`, `sweep/worktree/*`;
  - `arc-cli/src/exec/births/worktree.rs`;
  - `arc-cli/tests/sweep_worktrees.rs`, `sweep_worktrees/*`.
- **Lane B:**
  - `sweep/browser.rs`, `sweep/browser/*`;
  - `exec/births/browser.rs`;
  - `sweep_browsers.rs`, `sweep_browsers/*`.
- **Lane C:**
  - `sweep/process.rs`, `sweep/process/*`;
  - `arc-daemon/src/reaper.rs`, `reaper/*` (internals; `terminate::request` signature frozen);
  - `exec/births/process.rs`, launch-descendant attribution;
  - `sweep_processes.rs`, `sweep_processes/*`.
- **Contract (read-only in wave 2):** every other file listed above, including `sweep/owned.rs`, `sweep/births.rs`, `exec/births.rs`, `arc-ipc/src/sweep/{birth,owned,metrics}.rs`, `arc-storage/src/births.rs`, migration 0016 and `fixtures/sweep_daemon.rs`.

Wave 3:
- **Integration:** wiring and repairs in any file; it alone writes `docs/requirements/closing.md` and `traceability.md`.
- **QA:** it alone writes `qa.md`.
