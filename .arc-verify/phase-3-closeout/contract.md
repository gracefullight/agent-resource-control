# Phase 3 closeout: wave-1 seam contract

Base: HEAD 3d883c70, tree fbcfa6d5. Seam only: no lane behaviour, no test of a value a lane will change. No manifest, lockfile or migration changed.

## Migration decision
None (none was added). `births::record` already puts births of one `(resource_type, resource_identity)` on one `resource_objects` row with one `resource_leases` row per holder (session key, else job id), each birth keeping PID, start token and boot id. Docker resources already have `resource_objects` and `gc.*` rows. A `0018_*.sql` would have pinned `arc-storage/src/migration.rs`, `arc-daemon/tests/startup.rs` and `arc-storage/tests/job_meter_native_retention.rs`.

## Frozen interfaces (all serde-default, omitted when empty)
- `arc_ipc::sweep::inventory::InventoryEntry` gains `owners: Vec<CandidateOwner>`, `origin: Option<docker::CandidateOrigin>` and `anonymous_volumes: Vec<String>`.
- `CandidateOwner {vendor: Option<Vendor>, session_id, lease_state: LeaseState::{Active, Ended}}` (`ACTIVE`/`ENDED`, the `resource_leases.state` values) in `inventory/candidate.rs`; `valid_owners`: owned kinds only, at most 16, printable holder of at most 128 bytes, no holder twice.
- `ScanResult.entries: Vec<InventoryEntry>`: observed members a scan reports in detail (Lane A: merged candidates), in inventory entry order, at most 200, each in an observed scope of the result.
- `docker::CandidateOrigin::ArcCreated` (`arc_created`); `valid_container_fields`: only a `docker_container` entry carries an origin or volumes; at most 64 names of at most 128 printable bytes, each once.
- The daemon publishes all of them empty (`sweep/scan.rs`, `sweep/owned.rs`). Lane A fills owners and scan entries; Lane B fills the container fields. Lane A keeps the largest inventory inside `MAX_RESULT_BYTES`.
- Module roots (doc comments only): `arc_storage::leases` (Lane A), `arc_storage::container_artifacts` (Lane B), daemon `sweep::leases` (Lane A).
- Desktop slot: `apps/desktop/src/sweeper/sweeper-switches-panel.tsx` (`SweeperSwitchesPanel({sweep, open})`, renders nothing), mounted in `sweeper-privacy-view.tsx` after the telemetry panel. No new destination.
- `sweep_docker/docker-stub.sh` serves a test's `exec -- docker ps` on its exec route (logged to `exec.log` only).

## Seam tests (one per lane binary; measured on this host)
- Lane A `sweep_owner_merge` `seam_two_births_of_one_identity_from_one_vendor_share_one_resource_row`: two `hook-exec` births of one folder, one `resource_objects` row.
- Lane B `sweep_container_artifacts` `seam_exec_docker_ps_records_no_deletable_container`: an `exec -- docker ps` Job lists no container.
- Lane C `sweep_safety_suite` `seam_every_sweeper_switch_set_on_reads_back_committed`: 13 writable `sweeper.*` keys set ON read back ON.
- `arc-ipc` unit `closeout_candidate_fields_default_empty_and_belong_to_their_kinds`.

## Chief decisions restated
- Lane B evidence: ARC-created means the id captured from the Job's own local `docker run` (a `--cidfile` `arcctl exec` adds), corroborated by `docker inspect` (created inside the Job window): ATTESTED. A time-window match alone is INFERRED, a protected skip; remote contexts record nothing. Eligible once its Job has ended, §12.15 exclusions unchanged; `rm` then `volume rm`, reclaim Estimated. Non-ARC containers keep the 30/90-day rules; AT-SWP-19 is unchanged.
- Lane A: tests first; a second vendor's differing `ownership_level` merges fail-safe to the weaker level instead of `Conflict`; owners come from `resource_births` and the leases, never `owner_session_id` alone.
- Lane C refusal: the production `REJECTED/REVISION_EXHAUSTED` (revision seeded to 9007199254740991, then a write) on the registered bridge and built arcctl; `REVISION_CONFLICT` as a second Bun case. Rollback restores the daemon's committed value with the reason in plain words; a lost acknowledgement is "outcome unknown" plus a re-read. The first-ON notice reuses `first-run-acknowledgement.ts`.
- Phase 4: SAFE-006 item 4 and SWP-030 item 6 stay open HOST items, so integration states no Phase 4 precondition.

## Wave-2 ownership (one owner per file)
**Lane A (task-2):** `arc-storage/src/{births.rs,births/tests.rs,leases.rs}`; `arc-daemon/src/sweep/{births,owned,scan,metrics,leases}.rs`, `sweep/{worktree,browser,cache}.rs` and `sweep/{worktree,browser,cache}/**`; `arc-ipc/src/sweep/{inventory.rs,inventory/candidate.rs,inventory_tests.rs,birth.rs,birth_tests.rs}`; `arc-cli/src/sweep.rs`, `arc-cli/src/sweep/{scan,history,metrics,project,telemetry}.rs`, `sweep/project/**`; `arc-cli/src/hooks.rs`, `hooks/**`; `arc-cli/tests/sweep_owner_merge.rs`, `sweep_owner_merge/**`.

**Lane B (task-3):** `arc-daemon/src/sweep/docker.rs`, `sweep/docker/**`; `arc-cli/src/exec.rs` and `arc-cli/src/exec/**` (incl. `births.rs`, new `births/container.rs`, `endpoint_context/**`); `arc-cli/src/sweep/docker.rs`; `arc-storage/src/container_artifacts.rs`; `arc-ipc/src/sweep/docker.rs`; `arc-cli/tests/{sweep_docker,sweep_docker_jobs,sweep_docker_cadence}.rs`, `sweep_docker/**`; `arc-cli/tests/sweep_container_artifacts.rs`, `sweep_container_artifacts/**`; any migration and its three pins.

**Lane C (task-4):** `apps/desktop/src/sweeper/**` except `docker-status-panel.tsx`; `apps/desktop/src/bridge/{sweep-client.ts,sweep.types.ts,sweep-contract.ts}` and new `bridge/*` modules (`client.ts` is not edited); `apps/desktop/tests/{lifecycle.test.ts,contracts.test.ts}`, new `apps/desktop/tests/fixtures/sweeper-switch-*.ts`; `apps/desktop/src-tauri/src/{bridge,commands}/sweep.rs`, `src-tauri/tests/registered_commands.rs`, new `registered_commands_support/sweep_switch_refusal.rs`; `arc-cli/src/switch.rs`; `arc-storage/src/sweep_switch.rs`; `arc-cli/tests/sweep_contract.rs`, `sweep_contract/**` (new `switch_refusal.rs`); `arc-cli/tests/fixtures/sweep_daemon.rs` (additive); every other existing `arc-cli/tests/sweep_*/` support module (additive); `arc-cli/tests/sweep_safety_suite.rs`, `sweep_safety_suite/**`.

**No wave-2 writer:** `arc-storage/src/lib.rs`, `arc-daemon/src/sweep/mod.rs`, `arc-ipc/src/lib.rs`, `arc-ipc/src/sweep.rs`, `gc_ledger.rs` and `gc_ledger/**`, `connection.rs`, `sweep/{start_guard,safety,conversation,process,project,telemetry}.rs` and their dirs, every migration, `docs/requirements/closing.md`, `traceability.md` and this file. A lane needing one reports to the Chief.

## Wave 3
task-5 (integration) owns `closing.md`, `traceability.md` and this file and may repair any file. task-6 alone writes `.arc-verify/phase-3-closeout/qa.md`, once.

## SWP-025 scope
Recorded under SWP-025 in `closing.md` (SRS L1609, §12.15): Docker containers and their anonymous volumes created by an ARC-tracked Job on a local context; containers alone satisfy "container or VM".

## Measured durations (new binaries, this host)
- `sweep_owner_merge` (Lane A): 4 tests, 5.67 s (Lane A); 5.14 s (integration).
- `sweep_container_artifacts` (Lane B): 3 tests, 10.0 s (Lane B); 10.90 s (integration).
- `sweep_safety_suite` (Lane C): 2 tests, 10.37 s (runner log 2026-12-03T11-36-48); 8.84 s (integration).

## Docker documentation cited by Lane B
- `run --cidfile` writes the id, errors if the file exists: docs.docker.com/reference/cli/docker/container/run/ (and `container/create/`).
- `inspect` JSON, `Created`, `Mounts`: docs.docker.com/reference/cli/docker/inspect/; pkg.go.dev/github.com/docker/docker/api/types/container.
- Contexts, `Endpoints.docker.Host`: docs.docker.com/engine/manage-resources/contexts/.
- Anonymous volumes: docs.docker.com/engine/storage/volumes/; whole-second `CreatedAt`: docs.docker.com/reference/cli/docker/volume/inspect/.
- `com.docker.volume.anonymous` label: moby/moby#44216 (secondary source docker/cli#4028).
