# test-stability contract

Baseline `1fa8d58c`. "22:28Z" = check 2026-12-07T22:28Z (workspace run started 22:31Z), the newest passing check; "17:37Z" = check 2026-12-07T17:37Z; "scoped" = mid-cycle runner checks.

## Ownership

- Lane A: `traffic_native_tools.rs` (daemon, desktop), `traffic_native_tools/**` (`seed_cache.rs`, `go/seed.rs`, `fixtures.rs::settled()`). `native_fixture.rs` untouched (497 lines).
- Lane B / stability-closeout: `governor.rs`, `governor/**`, `policy_adaptive.rs`, `policy_adaptive/{rig,prepared,diagnostics}.rs`. `policy_daemon.rs` untouched.
- Lane C: `process_attribution/**`, `meter_quality.rs`, `traffic_python_tests/**`, `managed_exec/**`, `traffic_cli/**`, `main.rs`. `process_cleanup*.rs` unchanged.
- hook-order-regressions: `lifecycle_tests.rs`, `setup_lifecycle.rs`, `setup_lifecycle/{rig,uninstall_consent}.rs`.
- governor-time: `governor.rs`, `go_cache_seed.rs`, `go_seed_store.rs`. daemon-time: `project_fairness.rs`, `project_fairness/{serial,phase1_fairness/vendor}.rs`, `lineage_recovery.rs`, desktop `daemon_bridge_support/{mod,phase1_vendor_resources}.rs`.
- Integration: `seed_cache/run_scope.rs`, `timing.rs::settled`, product changes 2 and 3, `managed_exec/reaper_global_off.rs` polls, `managed_exec/protocol.rs::observed_status`, traceability prose, this file.

## Reuse mechanism

- `target/traffic-native-tools/seed-cache/<family>/<key>/<member>`; key = SHA-256 (12 bytes) of arch, OS, fixture sources, toolchain identity.
- Locks: `<family>/.lock` (eviction, removal); `<member>.build` (one builder, atomic `.complete`); `<member>.users`; `<member>.lease` (Swift slot).
- Idle other keys are evicted; the key is removed once both consumers of one parent `cargo` release it.
- Trace via `timing.rs`: `native-seed family=<swift|go|cmake> action=<build|reuse> key=<k>:<member> pid=<p>`.

## Seed counter

22:28Z workspace run (`family=stub` excluded); 17:37Z, 16:35Z and scoped `04-19-51` matched:

| family | action=build (daemon pid 7012) | action=reuse (desktop pid 71097) |
| --- | ---: | ---: |
| family=swift | 4 | 4 |
| family=go | 1 | 1 |
| family=cmake | 1 | 1 |

governor-time adds `governor-seed action=build|reuse`: scoped 20:35Z one build (7,200 ms); 22:28Z one reuse (0 ms, pid 20935).

## Seed cache size

After the 22:28Z run `target/traffic-native-tools` holds 0 KB (held Swift trees about 517 MB during the run; a leftover key measured 592.0 MB, so keys are removed at run end). governor-time persists `target/governor-go-seed`: 73,108 KB (`du -sk`). Total 73.1 MB, inside the 500 MB limit.

## Measured durations

22:28Z: 1,376.0 s; two failures, both passed alone, so the runner passed the check; under its 1,500 s limit, over the 1,200 s gate. Target 1,000 s; before: 1,224.6, 1,285.8, 1,209.5, 1,208.2 and 1,188.4 s; 17:37Z 1,402.8 s; 16:35Z (pre-repair) 1,905.4 s. Neither 1,000 s nor 1,200 s is claimed. Later checks: runner 2026-12-08T00:10Z on the final code, 1,455.0 s, passed outright; `main` after the port, 2026-12-08T01:12Z, 1,548.9 s in the test binaries, 4,178 passed and none failed, at load averages of 18 before and 50 after from unrelated host work.

| binary | before | 22:28Z |
| --- | ---: | ---: |
| traffic_native_tools daemon (210) + desktop (7) | 174.4-255.6 s | 88.48 + 64.74 = 153.22 s |
| process_attribution | 04-19: 138.17 s | 37.74 s |
| meter_quality | 04-19: 39.76 s | 22.92 s |
| traffic_python_tests daemon / desktop | 04-19: 43.73 / 89.16 s | 22.69 / 20.54 s |
| traffic_bun_scripts daemon / desktop | 04-19: 128.82 / 43.33 s | 30.35 / 10.55 s |
| managed_exec | 04-19: 334.98 s | 99.02 s |
| traffic_cli | 04-19: 167.68 s | 52.42 s |
| governor (39 / 9) | loaded median 577.6 s | 63.16 / 15.35 s |
| policy_adaptive | loaded median 18.8 s | 15.41 s |
| project_fairness / daemon_bridge | 17:37Z: 72.27 / 36.51 s | 61.84 / 23.83 s |

17:37Z native pair 154.45 s; settled(): 34 of 34 `signal=frontier`. Native repair: the hook was installed after the Meter thread started, so `settled()` could wait one 15 s idle cadence (native pair 595.3 s at 16:35Z).

Growth without recorded host load, 13:58 scoped to 22:28Z, in binaries untouched this cycle: `meter_readings` 15.00 to 28.36 s, `bounded` 25.26 to 31.27 s, `traffic_policy` 23.09 to 26.81 s. `admission_resources` (19.74 to 13.43 s) and `setup_lifecycle` (16.95 to 14.38 s) fell back from 17:37Z.

governor-time: local warm median 67.0 to 56.1 s; loaded N=10 10/10 (median 76.2 s). daemon-time, local medians: `project_fairness` 77.1 to 65.7 s, `traffic_cli` 64.8 to 61.0 s, `daemon_bridge` 35.3 to 32.6 s; the runner confirms `project_fairness` and `daemon_bridge`, not `traffic_cli`. `managed_exec` unchanged.

## Nondeterminism causes

- `registered_go_ordered_pairs`, `registered_go_execution_semantics`, `registered_cmake_ordered_pairs`: other seed builds and the first Meter hook pass overlapped the CLI's fixed 1.8 s budget. Fixes: `prewarm_all` barrier before any lock; `settled()` waits (60 s watchdog) for a later Meter `sequence` or an `attribution_frontier` row. No Actor SwiftPM N=10; 17:37Z and 22:28Z 210/210, 7/7.
- `native_process_attribution_separates_proven_estimated_and_unattributed`: first interval after a new baseline fell inside `begin_at`'s failed interval; `committed_after` (`phases.rs`). N=10 loaded: 2/10 to 10/10 (median 41.4 s, load 170-203).
- `governor`: starved sweep, Go seed overlap, `sqlite3` busy gap, BrokenPipe, first Meter pass (`first_meter_pass`, same signal as `settled()`). N=10: 0/9 to 10/10 (`governor-c`, median about 90 s, load 46-120).
- `policy_adaptive`: retention timer and sibling CLI preparations under starvation; `prepared.rs::settle` serialises launches. N=10: 10/10 at HEAD, 9/10 Lane B; final 10/10 under the recipe alone (`policy_adaptive-d`, median about 19.3 s, load 8-51) and 8/10 at load 126-252 (`policy_adaptive-c`, `policy_daemon.rs:349`). Residual below.
- Exposed by change 2 at 17:37Z, failed again alone: `lifecycle_tests.rs:342` frames_completed 5 and 6 against 3 (late DB_BUSY replies: `begin_shutdown` precedes `handlers.shutdown`; the test counts the replies it reads, still exact); `uninstall_consent.rs:93` and the round trip at `policy_daemon.rs:188` (snapshot during the first hook pass; `rig::start_settled`). N=10 loaded: 8/10 to 10/10, 0/10 to 10/10.
- `reaper_global_off` failed at 13:58, 20:20Z and 21:33Z: a status reconcile committed a later `updated_at_ms` before CLAIM's writer turn, so `valid_now` rejected it (`NOT_STARTED`; change 3). Status polls treat DB_BUSY as unobserved. Alone, 8 burners: 28/30 to 30/30; passed at 22:28Z.
- 22:28Z, passed alone: `capture_git::system::system_override_is_ordered_and_isolated_for_git_and_repository_gh` got by-design DB_BUSY from one status read (`capture_git.rs:117`); `observed_status` now re-asks only on DB_BUSY (60 s watchdog), also in `closing_shell/stages/harness.rs`. `sweep_global_off.rs:339` (crash rows 1 vs 2, untouched this cycle): recorded.

## Product code changes

1. `crates/arc-daemon/src/main.rs`: `runtime.shutdown_timeout(RuntimeLimits::default().shutdown_timeout)`; a starved sweep thread blocked exit. Fail-open kept.
2. `arc_meter::MeterWorker::start_hooked`; `meter::start`, `meter_cadence::hook`, `lifecycle.rs` install the hook before the first sample. Fail-open kept: METER_UNAVAILABLE, cadences and budgets unchanged.
3. `arc_storage::jobs::start` (`transitions.rs`): CLAIM/ATTACH use `now.max(job.updated_at_ms)`, as traffic's `ordered_now` does; regression test in `jobs/tests/transitions.rs`. Restores fail-open.
hook-order-regressions, governor-time and daemon-time changed no product code.

## Row counts unchanged

Phases 22/0/0/18, 67/2/0/2, 32/1/0/10, 66/1/0/41, 31/0/0/13, 0/0/0/10; toggles 26/0/0/4; clauses 7/0/0/1.

## Outstanding scope

- Residual: at about 15-30 runnable processes per core a starved CLI can exceed the fixed 1.8 s fail-open budget (`r013`); not removed.
- Recorded once, passed alone: `outage_lanes`, `registered_swift_execution_semantics`, `sweep_global_off`.
- Owner decision: shutdown order makes a queued client's DB_BUSY reply scheduling-dependent.
