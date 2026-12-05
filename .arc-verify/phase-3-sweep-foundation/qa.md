# QA: phase-3-sweep-foundation snapshot (task-6)

Snapshot `17ed1baa735666977a31753f6001bf5932052dc6` (tree `657deb58226a…`, parent `1d578abf`/`154ac9f6`). It holds task-1 repair 3 and the wave-2 deliveries of task-2, task-3 and task-4 (no diff). Product files match the mission worktree. Read-only oma-qa; QA ran no tests.

**Verdict: WARNING.** No HIGH product defect is open; M1 needs a Chief decision; no full-workspace, coverage or harness receipt covers this tree yet. traceability.md shows Phase 3 at 14 C / 5 P / 80 Pe / 9 B of 108, so C + B = 23. Phases 0-2 are unchanged at 22/1/0/17, 67/2/0/2 and 32/1/0/10.

## Receipts (`.agent-valley/integration-checks/`)
- R4 `2026-12-01T12-03-49-289Z.log`: last full run. `cargo test --workspace` took 1098.1 s (log 5578), coverage was >=80% per crate, and the harness passed. It predates repair 3.
- R5 `2026-12-01T14-29-45-721Z.log`, scoped to arc-cli, arc-daemon, arc-desktop, arc-ipc and arc-storage, covering the 16 repair-3 files. Fmt passed. Biome checked 121 files with no errors (log 5109). Bun passed. All 9 sweep binaries passed, each <15 s (log 1414-1505); full workspace, coverage and harness deferred to the final wave (5580).
- R6 `2026-12-01T15-06-19-871Z.log`, scoped to arc-cli[sweep_docker], arc-daemon, desktop and Bun, covering the 4 wave-2 files. sweep_docker passed 6/8.89 s. Bun passed 418/418, including the new uncertain-add dashboard case (log 2600). Biome was clean (2260), and the harness reported 0 violations with coverage skipped. Only failure: `native_python_lifecycle_and_compatibility`, which passed alone (2238-2242); recorded only.
- No product file is newer than R6's changed-files list. **Gap:** after `MIN_API` became 1.42, no runner rerun has covered `sweep_docker_cadence`, `sweep_docker_jobs`, `sweep_telemetry_producers` or desktop `registered_commands`. All fixture stubs report API 1.46 (`stub.rs:107`), and only `compat.rs:75` uses 1.41. Owner: runner final wave, task-5.

## Earlier findings, as observed on this snapshot
- B1 Biome (R1, carried to task-5): resolved, confirmed by R5 and R6.
- FR1 SWP-034 item 2, hex-named volume: resolved. `inventory.rs:310` counts a volume as anonymous only when it has the `com.docker.volume.anonymous` label. `volumes.rs:33,66-81` checks that a 64-hex named volume survives while the switch is OFF, and `:126-142` checks it is removed once ON.
- FR2 SWP-033 item 7, Compose volume: resolved. In `volumes.rs:99-157`, `shop_cache` survives with `Compose service running` and no reclaim, against an exact delete list.
- FR3 SWP-031 item 2, local DB inside a stale tree: resolved. `catalogue.rs:67-79` is used by `scan.rs:394` and `remove.rs:142`. `sweep_project_more/contents.rs:52-95` keeps `app.sqlite` and its `-wal`, and removes the `build/` control.
- FR4 AT-SWP-21 item 2, write or flush after OFF: resolved. `https.rs:123-147` gates every write, flush and shutdown through `Stage::while_live` (`stage.rs:64`), and `until_off` (`https.rs:153`) races `cancelled`. Unit test: `off_during_a_pending_write_writes_nothing_more` (`https.rs:339`).
- FR5 task-2 provenance: open at mission level, owner Chief. `refs/agent-valley/task-evidence/…-78686d2704d4d690-3/worker` resolves in neither this checkout nor the mission repository. task-2 attempt 10 reconciled Lane A at `cd2233b4` (review passed).
- FR6 contract.md timings: resolved. `contract.md:92-97` gives the measured 128.30→76.81 s, 94.57→65.71 s and 1214.8→1098.1 s, citing R4.
- H1, G1, G3-G6, SWP-031 venv: still resolved.
- **M1, decision open: SWP-030 item 6** (second filesystem) is EXTERNAL from Actor probe denials no runner step reproduces. Chief: accept, or set Partial with `Remaining: 6`.
- LOW, owner task-5: (a) `telemetry.rs:167` (`posted?`) keeps a batch the endpoint rejected with a 4xx at the queue head. (b) For a sent `sweep.roots` write, `bridge/governor.rs:75-78` turns a daemon refusal into `Uncertain`, and `:100-103` turns a connect failure into `Rejected` (wrong Settings reason). (c) closing.md does not state the Engine 23 / API 1.42 minimum. (d) The `ARC_SWEEP_CLOCK_SHIFT_FILE` and `ARC_SWEEP_PRIORITY_FILE` seams stay inert while unset.

## Assertions that cannot fail / weak
- W1 `sweep_telemetry/acceptance.rs:56` and `:144`: "no request while OFF" is checked right after OFF, before any delivery attempt has happened. The real proof is restart order and `boundary::*`.
- W3: FIFOs at `contents.rs:32-33` catch a blocking read, but a read opened with `O_NONBLOCK` would go undetected.
- W4 `sweep_docker/targets.rs:102`: after `:101`'s exact list, it adds coverage only for calls made before `skip`.
- W5 `compat::the_call_log_counts_rejected_docker_deletion_aliases` (`compat.rs:137`) tests only the stub.

## Row map
All 51 test names cited in the closing.md Phase 3 section (line 4437 on) exist (QA grep). Aliases (arc-cli unless noted):
P15 `scan::at_swp_15…`, P28 `scan::swp028…`, P17 `dependencies::at_swp_17…`, Reg `registration::swp026…`, P18 `protection::at_swp_18…`, C31 `contents::swp031…`, D19 `targets::at_swp_19…`, Cmp `compat::at_swp_20…`, Vol `volumes::at_swp_20…`, T21 `acceptance::at_swp_21…`; M = `sweep_project_more`, RC = desktop `registered_commands`.

Lane A
- SWP-026 Blocked (item 8, Windows): Reg, RC `sweep::*`, M `roots_list::*`, `negotiation::*`, dashboard Settings cases.
- SWP-027 Complete: P15, Reg, M `nested::*`, `contents::swp027…`, `scan_only::*`.
- SWP-028 Complete: P28, P15. SWP-029 Complete: P17.
- SWP-030 Blocked (item 6 = M1): P28, `protection::swp030_*`, P18, P15.
- SWP-031 Complete: P15, C31, P17.
- AT-SWP-15 Complete (P15). AT-SWP-16 Complete (P15). AT-SWP-17 Complete (P17). AT-SWP-18 Complete (P18).
- DEC-025 Complete: P28, P17, P15. ADR-015 Complete: P15, P28.
- Switches sweeper.project_roots (seam_a, Reg), sweeper.build_artifacts (P28) and sweeper.dependency_dirs (seam_a, P17): all Complete.

Lane B
- SWP-032 Blocked (items 7-8): `cadence::swp_032_*`, Cmp, RC `sweep_docker::*`, seam_b.
- SWP-033 Blocked (item 10): D19, Vol (Compose).
- SWP-034 Blocked (item 4): Vol, `recovery::a_deleting_volume…`.
- SWP-035 Complete: D19, `jobs_exec::*`, `jobs::*`, RC history.
- AT-SWP-19 Blocked (item 4): D19, cadence.
- AT-SWP-20 Complete: Cmp, Vol.
- DEC-026 Blocked (item 3): D19, Cmp, Vol.
- ADR-016 Complete: Cmp, cadence, Vol.
- Switches sweeper.docker and sweeper.docker_named_volumes: Complete (Vol, Cmp).

Lane C
- AT-SWP-21 Complete: T21, `the_bridge_switch_request…`, RC `sweep_telemetry::*`, `boundary::*`, `https.rs:339` (W1 applies).
- DEC-027 Blocked (item 4, live Aptabase): seam_c, the lifecycle first-run panel cases, T21.
- ADR-017 Blocked (items 7-8): producers, T21, the lifecycle fetch trap, boundary.
- Switch telemetry.enabled Complete: seam_c, T21, RC, boundary.

## Phase 3 DoD (L3172)
- (a) No deletion in an unregistered folder: P15. `scan.rs:91-98` keeps the unregistered `legacy/target` and the non-Git `notes/target`, and asserts a single history entry.
- (b) No deletion of a gitignored file outside the catalogue: P15 (`scan.rs:76-90` keeps `.env`, `local.db`, `scratch/` and tracked files byte for byte), plus C31, P28 and P17 (`py/env`).
- (c) No named-volume deletion while its switch is OFF: Vol (`volumes.rs:57-86`), including the hex-named volume.
- (d) A reclaimed amount and an audit record for every delete: P15 `scan.rs:99-107` (exact gc.delete.started/completed pair with `reclaimed_bytes`), D19 `targets.rs:179-186`, Vol; `remove.rs:32,245` reports bytes freed before a stop.
- "AT-SWP-15 to 21 pass": passed in R5 and R6. The phase close still needs the final-wave full-workspace, coverage and harness gates on this tree.

## Fixtures
No violations found.
- Cleared env `sweep_project/lab.rs:107,135,166`; `LLVM_PROFILE_FILE` passed at `sweep_telemetry/support.rs:139`.
- Receiver binds `127.0.0.1:0` (`receiver.rs:139`).
- Sleeps are polls on observed state with 60 s watchdogs (`lab.rs:154-160`, `recovery.rs:31-35`); age is past mtimes.
