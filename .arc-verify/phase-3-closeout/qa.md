# Phase 3 closeout: independent QA (task-6)

Snapshot reviewed: commit 20b6a3ea (tree 9b38486b) = baseline 3d883c70 (tree fbcfa6d5) + task-1..task-4. task-5 (integration) is not in it. Read-only (oma-qa). I ran no cargo, Bun, coverage or harness. The binary times are the lanes' and runner's figures, not mine.
Rows: SWP-024, SWP-025, NFR-008, G-06, NFR-021, AT-GUI-03.

## Verdict
No blocking defect in this snapshot. Every HOST item has a named test on a production path. Open gaps and weak assertions are listed below; none contradicts an item's wording.

## Per HOST item
"Prod" = built `arcctl` or the registered bridge, then a real daemon, in a temporary HOME.

| Row/item | Named test | Prod | Notes |
|---|---|---|---|
| SWP-024.1 | `sweep_owner_merge` `merge::swp_024_item_1_two_vendor_sessions_of_one_profile_are_one_candidate_with_both_owners` | yes (`arcctl launch claude-code` / `codex`) | 1 resource row, 2 ACTIVE leases, 1 scan and 1 inventory entry with both vendors and sessions, footprint counted once |
| SWP-024.2 | `merge::swp_024_item_2_a_merged_profile_is_deleted_only_after_every_owner_ended` | yes | protected skip names the active codex owner, no `gc.delete.started`; ended lease audited; then VERIFIED, reclaim >= 64 KiB, leases ENDED |
| NFR-021.2 | `restart::nfr_021_item_2_restart_keeps_live_leases_and_releases_exited_and_reused_pid_holders` | yes (SIGKILL at the observed `browser-delete` barrier, restart) | live lease ACTIVE; exited and reused-PID leases ENDED, each with one `session.closed` row; deleted only after every lease is released |
| SWP-025.1 | `sweep_container_artifacts` `cases::swp_025_item_1_arc_created_container_is_removed_with_its_volumes_only_when_allowed` | yes (`arcctl exec -- docker run`, offline stub) | ATTESTED rows; scan-only and `sweeper.docker` OFF delete nothing; `rm` before each `volume rm`; Estimated 7,596 B; 5 delete audits; `arc.protect` kept |
| SWP-025.2 | `cases::swp_025_item_2_containers_not_created_by_arc_are_kept_and_remote_records_nothing` | yes | same-named `web` created inside the Job window: no `rm`, INFERRED protected skip; 20-day container (unnamed): no `rm`; remote context: no cidfile, no record |
| AT-GUI-03.1 | `registered_commands` `sweep_switch_refusal::at_gui_03_registered_sweep_switch_set_returns_revision_exhausted_and_changes_nothing`, plus 5 Bun cases in `apps/desktop/tests/lifecycle.test.ts` "Sweeper switch panel rollback (AT-GUI-03)" | Rust: yes (registered command). Bun: component with a fake invoke (as planned) | Rejected/RevisionExhausted; value, revision, `updated_at` and audit count unchanged; UI shows the cause in the `role=status` region the switch points to; one `sweep_switch_set`, no re-write |
| AT-GUI-03.2 | `sweep_contract` `switch_refusal::at_gui_03_revision_exhausted_refusal_through_arcctl_leaves_value_revision_and_audit_unchanged` | yes | stderr `SWITCH_REJECTED: REVISION_EXHAUSTED: ...` (no "changed elsewhere", no "try again"); JSON record; value, revision and audit count unchanged |
| NFR-008.1, G-06.1 | `sweep_safety_suite` `nfr_008_g_06_safety_acceptances_together_delete_only_their_decoys` | yes (one HOME, one daemon, `arcctl sweep run`) | all 11 AT-SWP ids; byte snapshots plus PID and identity checks; every decoy deleted; wrong-deletion count from `gc.delete.started` = 0 (printed and asserted). Runner time 10.37 s |

## Specific checks
- Merge level: `births.rs` `weaker()` keeps the weaker level instead of returning `Conflict`. Browser `agent_owned()` (`browser/store.rs`) needs created + PROVEN/ATTESTED, so a weaker merged owner leaves the profile inventory-only. Owners come from `resource_leases` + `resource_births`/`jobs` (`arc-storage/src/leases.rs` `owners`, `vendor_of`), not from `owner_session_id`. OK.
- Lease release: `leases::release` ends the lease and appends `session.closed` (kind, vendor, cause; no holder digest, no path) in one transaction. Reconcile runs on the first cadence tick (`browser.rs`) and at the start of every pass, and fails closed on an unverifiable holder. OK.
- Recycled PID: simulated. `rig.rs:169-199` rewrites the recorded start time with sqlite3 while the daemon is down. This exercises the start-time comparison, not a real recycled PID.
- SWP-025 evidence: `pass/artifacts.rs` `capture` needs both the cidfile id and inspect `Created` inside the Job window. A window-only match goes to `inferred` (protected `PROTECTION_ORIGIN_INFERRED`). The cidfile is read with O_NOFOLLOW, as a regular file, at most 128 B. OK.
- Non-ARC containers keep `plan::decide` (30/90 days). `apply` never relabels a non-ARC engine decision. OK.
- The refusal is production code: `sweep_switch.rs:118-122` (`before.revision == MAX_SAFE_INTEGER`), with no test-only branch. The arcctl message is keyed on the reason (`switch.rs` `rejection_message`). OK.
- Safety suite: reuses `sweep_project/lab.rs`, `sweep_worktrees/rig.rs`, `sweep_processes/lab.rs`, `sweep_browsers/lab.rs`, `sweep_docker/{stub,support}.rs` and `sweep_telemetry/*` through `#[path]`. AT-SWP-16 is the at_swp_15 project lab scenario (`folders.rs`). The AT-SWP-09 barrier is awaited.
- Hygiene: children get `env_clear`, a temporary HOME, an explicit PATH and `instrumentation::forward` (LLVM_PROFILE_FILE). Docker is the stub; browsers are stubs; the remote address is TEST-NET 192.0.2.10 and is classified only. Sleeps are 5-10 ms poll steps inside 60 s observed-state watchdogs. Children are `OwnedChild` (kill on drop). No `#[ignore]`, `.only` or `.skip`.
- 500 lines: no non-test changed file is over 500. `sweep_browsers/lab.rs` is exactly 500, at the cap. `*.test.ts` files are exempt.

## Assertions that cannot fail, or are weak
1. `lifecycle.test.ts:562` and `:622`: the panel never flips the switch before the ack, and each refusal reply carries the same value as before the click. So "rolled back" checks the same thing as "unchanged" and cannot tell a restore from the reply apart from keeping the old value. It still fails if the UI shows the requested value. SRS §15.6 says "optimistic update, then ACK"; the panel follows §15.7 and the goal (committed state only after the ack).
2. `cases.rs:365`: `recorded.iter().all(...)` passes trivially when no artifact rows exist. The `rm {arc}` assertion covers that case.
3. `cases.rs:374`: `gc.skipped.protected >= 1` is weak. Item 1 checks no `sweep metrics` value.
4. `suite.rs:229`: the "zero non-loopback sends" check compares telemetry's connect counter with the receiver's accepts, so it covers only sends from telemetry.
5. `ledger.rs:44`: the wrong-deletion count reads only `gc.delete.started`. A deletion outside the ledger is caught only by the snapshot and survival checks.

## Production-path gaps (non-blocking for the item wording)
- G1 (task-5): `crates/arc-daemon/src/sweep/scan.rs:238-239` publishes `origin: None` and `anonymous_volumes: []`. In this snapshot the contract's container fields are unfilled; the ARC marker exists only as `catalogue_class`. The task-3 handoff names the fix (`container_artifacts::inventory_fields`).
- G2 (task-3): ARC volume candidates appear only in run results and history, not in `sweep scan` or `sweep inventory`. The goal's shared rule asks for all three.
- G3 (task-3): `docker create` is never captured (DET-011 classifies only `run`). A hook-exec `docker run` gets no cidfile and becomes an INFERRED protected skip, which fails safe. SWP-025 is proven only through `arcctl exec -- docker run`.
- G4 (task-2): end-to-end merge and lease proof covers the browser-profile kind on macOS only. `worktree/store.rs:138` ends dead worktree leases with no `session.closed` row and no PID-reuse cause. Cache kind is untested.
- G5: SWP-024/025 and AT-SWP-03/13 tests compile only on macOS (`cfg(target_os = "macos")`). This host is darwin.
- G6 (task-3): `<data dir>/docker-artifacts/<job id>/` directories are never removed.
