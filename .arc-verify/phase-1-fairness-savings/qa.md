# Snapshot QA: phase-1 fairness and savings

Reviewed snapshot only. Skill: oma-qa. Command exits are retained snapshot runs; this correction did not re-execute them. Report size 7988 bytes.

## Identity

Snapshot `d455a044d2df590bcd5a77ac6261a165d86ccf2b`, tree `1bcac11038cb42729f7795c365a096f5d14ef9d2`. Parent `d81a1b7c387d932a4910efecc5dd547b536ceb83`, tree `82f6f2c25121bd1db438542aa8537d7d4b84d793`; `git merge-base --is-ancestor` exited 0. Attempt-1 delivery `parallel/deliveries/066e0a7b2eff574b-98c4ca9fa7207111-1/delivery.json`: `workerHead` equals that commit and the patch adds only qa.md. `-1` refs and branch are absent here. Checkout HEAD `15f042ce58107d2e98e801e33fcb7b6a0a6ad01d`, tree `9b329208354a861d8c02f06dfb6a888cc8398a7c`, is a later task-6 input. Citations are `git show` of the snapshot. `av.yaml`: `Operation not permitted`.

## Ledger

`closing.md:2148` TRF-013 Partial, remaining 2–5, still “not implemented”. `:2182` DEC-010 Partial, remaining 2–3, same stale sentence. `traceability.md:26-33` Complete/Partial/Pending/Blocked: Phase 0 22/1/0/17; Phase 1 64/5/0/2 of 71; Phase 2 4/8/30/1; Phase 3 0/5/103/0; Phase 4 0/15/29/0; Phase 5 0/1/9/0. Matrix TRF-013 `:628` and DEC-010 `:872` stay Partial. Task-5 owns both files. Snapshot `contract.md` is 7976 bytes; `:17-18` still requires at most one earlier-vendor grant after the other vendor queues. `scheduling/safety.rs:129-130` starts protection later (B1). B3’s 100-to-1 sentence is unconditional.

## Blocking

### B1. TRF-013 item 2 vs enqueue counting. HIGH. Static.

`scheduling/safety.rs:129-130` sets `vendor_head` only for `vendor.is_some() && representative(..., false)`. Protection starts at a known-vendor FIFO representative. `composition.rs:213-216` counts passes from `since(|v| v==vendor || Unknown)` after the barrier (`.min(until)` `:184`). `unknown_barrier_preserves_vendor_enqueue_count` (`composition.rs:36`) and `trf_013_vendor_bound_counts_grants_before_unknown_barrier_clears` (`phase1_fairness.rs:67-68`) name an enqueue count; counting starts after the unknown barrier. `vendor.rs:79` (`before <= 1`) has no unknown entry.

Owner: task-5. Align `contract.md:17-18`, `scheduling/safety.rs:129-130`, and that test on one window. Restore a true enqueue count, or amend the contract and rename the test to the admissibility window. Item 2 stays Partial until then.

### B2. Foreground can pass an unknown signal. HIGH. Static.

`scheduling.rs:247-261` can admit an earlier index when a `Some(Background)` waiter cannot fit. `representative(..., true)` (`:131`) skips a missing vendor. `Some(Unknown)` differs from `signal.is_none()`. Defaults `arc-traffic/src/lib.rs:60-88`: BUILD 2000 ms/2 GiB, TEST and LINT 1000/1 GiB, budget 2000/4 GiB. Hold TEST and LINT; queue unknown BUILD in A, foreground Cursor TEST in A, background Claude BUILD in B (A’s BUILD turn newer). After releasing TEST, B cannot fit beside LINT, so the foreground TEST can pass A’s unknown entry. No regression records that grant.

Owner: task-5, `crates/arc-storage/src/jobs/traffic/scheduling.rs`. Preserve the unknown-signal barrier and test this queue.

### B3. Unconditional 100-to-1 sentence remains. HIGH. Static.

Blob `fbb6aa1d67ac5e754df5b88809e720607aea9f80`, `docs/managed-exec.md:118`, still says 100 jobs of one vendor yield at most one earlier-vendor grant before a later vendor job, in one project or across projects. That sentence is unconditional. The next sentence only rejects enqueue-time counting for alternating vendors and for `A/Cursor`, `A/unknown`, `B/Cursor`, `A/Claude`. It omits Cursor@A, unknown@A, 99 Cursor@B, Claude@A: unknown FIFO and the project bound grant Cursor@A and a Cursor@B job before Claude@A. `composition.rs:44-46` (`phase1_fairness.rs:72`, `assert_bounds:213`) checks the four-job window only.

Owner: task-5, `docs/managed-exec.md` plus a project-fairness test. Qualify line 118 with the admissibility condition and add that 100-job mixed-attribution case.

### B4. Cancel-before-exec still runs. HIGH. Retained.

`watch_launch.rs:135` checks `shared.cancelled()` before `before_exec` (`:145`) and `sigprocmask(SIG_SETMASK)` (`:154`). `:152-153` says a blocked inherited signal does not stop exec. Retained `cargo test -p arc-cli --bin arcctl -- foreground_group_sigint_reaches_workload_once foreground_group_sigquit_reaches_workload_once blocked_inherited_signal_after_last_check_cannot_start_workload --test-threads=1` exited 101 (0 passed, 3 failed). Panics at `supervise_interleavings_tests.rs:471` and `:482`.

Owner: task-5, `watch_launch.rs`. After `before_exec`, re-check cancellation and skip `execv` while the inherited mask blocks the signal.

### B5. Orphan ownership and a removed control. HIGH. Retained.

`tree.rs:3-7` drops identity after the marker closes and the creator was unobserved. `tree_macos.rs:92-98` admits a known creator or marker holder. Group and age are not ownership.

Retained `managed_exec` run of both orphan tests exited 101 (0 passed, 2 failed). The `usage_summary` filter ran 0 tests (8 filtered, exit 0). Panics: `orphan.rs:470` `[("off", 37594), ("on", 37604)]`; `:323` `off-terminal` still `VerifiedMatch`.

`b77a2e4615143bfb6edb80124bea41b0738d9bd8` `orphan.rs:147` asserted `probe_live == VerifiedMatch` immediately before SIGINT. Snapshot `orphan.rs:313-315` omits it. `wait_for_descriptor_closure` (`:33-43`) reads the PID (`proc_pidpath`/`proc_pidinfo`) and skips `start_token`. `assert_ne!(probe_live, VerifiedMatch)` (`:323-326`) passes on `Indeterminate`. `probe_live` (`process_identity.rs:278-293`; permission note `:256`) returns `Indeterminate` for an invalid identity, unreadable boot id, or a start-time error other than `NotFound`/`ESRCH`. `tree.rs:205-208` records that as unverified, not exit. Shared-terminal `orphan.rs:454-455` has the same hole; `:458` counts only `VerifiedMatch`.

Owner: task-5, `orphan.rs`, `tree.rs`, `tree_macos.rs`. Restore the pre-cancellation `VerifiedMatch` control. Keep `Indeterminate` unverified. Own the orphan without group/age heuristics or signalling unrelated processes. If no mechanism exists, leave ownership unresolved.

### B6. One group signal delivered twice. HIGH. Retained.

`signals.rs:73` `kill(root, signal)` while root stays in the observer group. The B4 run failed both group tests at `supervise_foreground_signal_tests.rs:196` (`"2\n2\n"` vs `"2\n"`, `"3\n3\n"` vs `"3\n"`). Retained observer-only SIGINT and SIGQUIT tests exited 0 (2 passed).

Owner: task-5, `meter/savings/signals.rs`. Skip the direct kill when the group signal already reached root; keep observer-only delivery and both counts.

## Present in source; not run here

Assertions can fail. TRF-013 tests: `trf_013_item_2_vendor_bound` (`phase1_fairness.rs:32`; `vendor.rs:79,87,110,115`); item 3 `trf_013_item_3_verified_foreground` (`:37`; `foreground.rs:170` `tcgetpgrp`, `:23` `setpgid`); item 4 `trf_013_item_4_aging` (`:42`); item 5 `trf_013_item_5_backfill` (`:87`). DEC-010: `dec_010_item_2_vendor_cost` (`phase1_vendor_resources.rs:138`, SQL `:117-130`, `:260-285`); `dec_010_item_3_estimate` (`phase1_savings.rs:301`, mismatch `:370-376`, negative `:397-401`). `estimate` (`crates/arc-ipc/src/meter/savings.rs:185-191`) keeps negative `saved_ns` labelled Estimated; `:147-183` returns Unavailable on mismatch. Panel: Estimated versus Measured `reclaimed_label`. `vendor-resources-panel.tsx:88` ignores `active_sessions`.

## Gaps

`desktop-refresh-controller.ts:452-470` omits vendor `expire` (`vendor-resources-read-state.ts:30`). Savings has none. Late-signal guard follows `controller.join()` (`supervise_interleavings_tests.rs:364`). Stop, resume, completion, and owner-death were not re-run. ISO/IEC 25010: B3 and the removed pre-cancel check are missing conditions. Unverified here: workspace test, fmt, clippy, Bun, coverage, harness, SwiftPM, screens, Serena, and the named production tests. Task-5 repairs B1–B6. Both rows stay Partial on this snapshot.
