# QA: test-stability lane snapshot

Snapshot e81ba209 (tree 41bb9366) vs 1fa8d58c, read-only, no QA test run. Hashes match `/tmp/closeout/final-code-hashes.txt` (`meter_settled.rs`: later comment edit only); `phases.rs` c5f5a0452b20. Paths: crates/*/tests unless stated. Verdict: PASS (no CRITICAL/HIGH/MEDIUM); LOWs, one overload residual.

## (1) Weakening
- No test removed; no `#[ignore]`/`#[should_panic]`. Added: 6 stub tests (`seed_cache.rs`, `run_scope.rs`), `go_seed_store.rs:191,226`, regressions `arc-meter/src/worker_tests.rs:257`, `arc-storage/src/jobs/tests/transitions.rs:227`. Moved, not removed: `governor/native_recovery.rs:184`, `cmake/project.rs:92`, `go/seed.rs:72`.
- Changed expectations, still exact: `frames_completed == 3 + late`, each late reply DB_BUSY with its own id (`arc-daemon/src/lifecycle_tests.rs:342-364`). `stable_snapshot` also excludes the interval store and sidecars; excluded files except `-journal` must still exist (`setup_lifecycle/uninstall_consent.rs:77-106`).
- Accept a failed pass: `assert_ratio_or_failure` (`process_attribution/summary.rs:406-427`); store prefix match (`:252-278`); first sighting per stretch (`:360-396`); failed intervals only before `restarted_ms` (`process_attribution.rs:390`).
- Tolerances: `meter_read` retries only on METER_UNAVAILABLE (`process_attribution/fixture.rs:478`); reaper `polled`: DB_BUSY = unobserved (`managed_exec/reaper_global_off.rs:146`); governor: only BrokenPipe/ConnectionReset on the peer reply (`governor/execution.rs:386-407`). No retry on an untracked start.
- Converted preparation watchdog: governor Go seed, 180 s floor + 60 s idle, no cap (`go_cache_seed.rs:117`, `owned_tree.rs:198-232`). PID-reuse watchdog re-arms per attempt (`phases.rs:204-211`).
- Scenario shape: vendor A wrappers spawn in batches of 4 (`project_fairness/phase1_fairness/vendor.rs:49-94`), each observed QUEUED before the next batch and B; count, grant and cancel checks unchanged.
- `policy_adaptive/prepared.rs:33-43`: one observed wait (60 s watchdog). No sleep lengthened or bound tightened.

## (2) Assertions that cannot fail
None in changed code; `policy_adaptive/diagnostics.rs` asserts nothing. Weak: `summary.rs:420-426` passes on any earlier Failed witness line; `run_scope.rs:150` checks only readability when the parent is not `cargo`.

## (3) Count assertions
Exact: Go `==1`, `builds("go",key,"seed")==1` (`go/projects.rs`), CMake `==1`, Swift `==4`/`[1,1,1,1]` (`relocation_tests.rs`). Stub tests fail on a second build: `builds==1` after 4 concurrent + 1 later acquirer (`seed_cache.rs:371-398`, `go_seed_store.rs:191-223`). Runner 22:28Z: `action=build` 1/1/4, `action=reuse` 1/1/4 (go/cmake/swift).

## (4) Causes
**MEDIUM-1: closed.** `arc-meter/src/worker.rs:266-275` publishes, runs the hook, then waits a cadence, so a larger `sequence` or new `attribution_frontier` row proves pass 1 returned. `traffic_native_tools/fixtures.rs:80-111`, `governor/meter_settled.rs:42-64`, `setup_lifecycle/rig.rs:307-335` wait for either. Earlier LOW (hook after publication 1) removed by change 2 (`lifecycle.rs:159`).

| Test | Cause | Verdict |
|---|---|---|
| registered_go_ordered_pairs | seed builds + first hook pass overlapped a locked scenario (`traffic_native_tools/mod.rs:48`, `fixtures.rs:80`) | **unclear**: overlaps removed; no loaded N=10 (SwiftPM runner-only); runner 22:28Z 210/210 |
| registered_go_execution_semantics | same | **unclear** |
| registered_cmake_ordered_pairs | same | **unclear** |
| native_process_attribution_separates_proven_estimated_and_unattributed | failed pass at `begin_at`; untracked start; deferred-tx BUSY | **removed**: `committed_after` (`phases.rs:255-286`), IMMEDIATE tx (`lease.rs:138`), burners paused |
| governor | sweep at exit; Go seed overlap; locked sqlite read; BrokenPipe; first hook pass | **removed**: retention seam (`native_recovery.rs:43`), `Once` barrier (`governor.rs:262-264`), `.timeout 10000`, `first_meter_pass` (`:72,130`) |
| policy_adaptive | sibling CLI preparations competing in the 1.8 s budget (`prepared.rs:5-32`) | **removed** for that cause: `settle` (`rig.rs:137`); 10/10 twice. Overload residual **not removed** |

policy_adaptive: under the recipe, final test code passed 10/10 twice: `-d` (load 8-51) and `-final` (load 79-114, ~10-14 runnable/core, current product). `-c` (same test code, unrelated host work, load 126-252 = 16-31/core): 8/10. Runs 3-4 hit the watchdog at `policy_daemon.rs:349` with arcctl `TRACKING_UNCERTAIN`; run 3 then also panicked at `native_fixture.rs:344`. Run 3's failing CLIs ran alone (spawned 3.5 s and 5.1 s apart): a starved CLI overran the product's fixed budget (`crates/arc-cli/src/exec/preparation.rs:18`, unchanged per the goal). Above ~15 runnable/core correctness still depends on host speed; up to ~14 none failed. `-c`/`-d` predate change 2; the `-c` failures were mid-scenario launches it does not affect.

Loaded N=10 (ncpu `yes` burners, target alone), verified:

| Target | Before | After | Source |
|---|---|---|---|
| governor | 0/9 | 10/10 (39/39, med 72.6 s, load 5-85); 10/10 (37/37, med 91.0 s, load 46-120) | `/tmp/laneb/before-governor`; `/tmp/closeout/governor-{final,c}` |
| policy_adaptive | 10/10 at HEAD | 10/10 (load 8-51); 10/10 (med 19.6 s, load 79-114); 8/10 (load 126-252) | `/tmp/laneb/before-policy_adaptive`; `/tmp/closeout/policy_adaptive-{d,final,c}` |
| native_process_attribution... | 2/10 | 10/10 (med 40.2 s, load 99-175); 10/10 (med 41.4 s, load 170-203) | `/tmp/lanec/pa-head-summary.txt`; `/tmp/closeout/process_attribution{-final,}` |

governor-final: tied to sources by event order, not hash. `/tmp/lanec-pa`: `nice(5) failed` (normal-priority burners).

## (5) Frozen public items
`git diff 1fa8d58c` empty for `traffic_bun_scripts/**`, `traffic_cli/process_cleanup{,_support}.rs`, `support/**`, `fixtures/policy_daemon.rs`.

## (6) Fixture rules
arcctl stderr: per-child files, no shared pipe (`policy_adaptive/rig.rs:121`). `meter_settled.rs` sqlite3 inherits env (read-only). Go seed is an owned tree killed on drop. New waits ≥60 s; stub tests clean up. Lane C follow-ups (`meter_read` retry: see (1)):
- `fixture::proven_lease` (`fixture.rs:464`): an untracked start is a named 60 s failure.
- LOW: `lease.rs:37-41,78-82` `pause()`/`resume()` not panic-safe. Fix: RAII guard resuming in Drop.
- LOW: `traffic_cli` calls `projects()` under `support::serial()` (`traffic_cli/measurement.rs:68-72`). Fix: prepare before `serial()`.
- `committed_after` time-to-state grows with load; a timeout fails, never passes wrongly.

## (7) Cache
`evict` removes idle non-current keys under the family lock (`seed_cache.rs:242`); `finish` removes a key once both consumers release it (`:256`, atexit `release_held` `:309-324`); `run_scope.rs` drops it at exit when no peer package follows. Bounded by generations, not size. contract.md (not QA-measured): 0 KB left in `target/traffic-native-tools` (Swift ~517 MB while held), 73.1 MB `target/governor-go-seed`.

## (8) Product code
1. `arc-daemon/src/main.rs:43-59`: `runtime.shutdown_timeout` (3,500 ms) after `block_on(serve())`.
2. `arc-meter/src/worker.rs` `start_hooked`; `meter.rs`, `meter_cadence.rs`, `lifecycle.rs:158-159` install the hook before the first sample; sampler failure still yields METER_UNAVAILABLE.
3. `arc-storage/src/jobs/transitions.rs:186`: `now.max(job.updated_at_ms)` instead of rejecting CLAIM/ATTACH; observer check kept.

Fail-open kept; change 3 removes a refused execution. `git diff 1fa8d58c -- crates/arc-cli/src` is empty.

## (9) Line limits
`support/native_fixture.rs` 497, `process_attribution.rs` 495; largest changed `.rs` `lifecycle.rs` 499, `summary.rs` 498. `attribution.c` 594 (`.c` unchecked).

## Blockers
None reproducible in delivered code under the recipe. Residual risk, not blocker: above ~15 runnable/core one starved `arcctl exec` can overrun the product's fixed 1.8 s budget and policy_adaptive fails TRACKING_UNCERTAIN (`policy_adaptive-c`, 8/10).
