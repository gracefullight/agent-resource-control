# Phase 3 conversation and cache: independent QA

Snapshot reviewed: commit 64707756 (tree 595571ee), i.e. lanes A, B and C on base e252b1bd, before integration. Read-only code review; no tests were run. Pass results quoted are from the runner logs cited in the lane reviews: sweep_conversations 6/6 in 4.10 s, sweep_caches 8/8 in 11.75 s, sweep_safety 8/8 in 10.18 s.

Production path (all three binaries): built `arcctl` with `env_clear`, a temporary HOME, an explicit PATH and a real daemon. Lane A installs the hook with `arcctl hooks install claude` and runs it as `/bin/sh -c` with a recorded payload (`sweep_conversations/lab.rs:152-242`). Lanes B and C create births through `arcctl exec`. Ages come from `ARC_SWEEP_CLOCK_SHIFT_FILE` and limits from `ARC_SWEEP_LIMITS_FILE`. Waits use `lab::wait` with a 60 s watchdog; no test sleeps except fixture polls. Children and the daemon are killed on drop. No test is `#[ignore]`d.

## Blocking findings
- **B1, task-lane-b.** In `sweep_caches/pressure.rs:208-209`, `background 1` cannot fail for the cache pass, because every cadence tick runs `project::cadence`. Its first `recover` (`project.rs:216,383`) calls `pipeline::blocking(true)`, which reaches `Background::enter` and writes that same line (`project/pipeline.rs:59-66`, `priority.rs:14-27`). SWP-019 item 1's low-priority half is therefore unproven. Fix: record the kernel state read inside `cache/pass.rs:88` on the cache trace, and assert it there.
- **B2, task-lane-c, or task-integration naming a test.** MET-030 item 1 lists active session, personal browser, unverified owner and active process. `sweep_safety.rs:207-233` covers only unverified owner and active process. No test asserts `gc.skipped.protected` for the active-session or personal-browser cases (grep finds only `sweep_safety.rs`).
- **B3, task-integration.** `db_worker/traffic_fault_tests.rs:139` answers only `meter.*` with UNSUPPORTED. It is unchanged in this snapshot, so the `sweep.birth` that `arcctl exec cargo` now sends fails `real_cli_executes_once_when_replies_are_lost_before_and_after_commits` in the `arc-daemon` bin, `db_worker_unit`, `memory_pressure` and `worker_runtime`.
- **B4, task-integration.** SWP-001 item 1 has no single inventory over the process, Worktree, browser, conversation and cache kinds. Every lane test uses `--kind` (`sweep_conversations/lab.rs:275`, `sweep_caches/rig.rs:201`). The headless inventory at `sweep_headless/journey.rs:307` holds only project and Docker entries, and the change at `journey.rs:35-49` checks only scan kind names. Item 2 is shown for conversation only (`guards.rs:18`).

## Lane A rows
- **SWP-014**: item 1 by `at_swp_08_met_023_…` (`sweep_conversations.rs:57`) plus the held-open recheck at `guards.rs:167` and the active session at `guards.rs:78`; item 2 at `:122-131` and in `privacy.rs`; item 3 by `at_swp_12_…` (`guards.rs:18`). This is the production path.
- **AT-SWP-08**: items 1-3 at `sweep_conversations.rs:57` and `privacy.rs:37`.
- **AT-SWP-12**: items 1-2 at `guards.rs:18-46`.
- **SAFE-015**: item 1 at `:122-125`; item 2 at `:145-155`. That check cannot fail today, because no product string says undo or restore; it is a regression guard only.
- **DEC-018**: item 1 at `:57`; item 2 at `guards.rs:78` and `:65-79`.
- **MET-023**: at `:118-120` and `guards.rs:46,61,67`.
- **R-010**: item 1 at `guards.rs:87-93,115,157`; item 2 at `guards.rs:94-111` and `format.rs:149`.
- **SAFE-009, NFR-013**: `safe_009_nfr_013_adr_009_…` (`privacy.rs:37`) reuses the AT-SWP-21 receiver with markers planted in content the daemon reads. There is no network capture, so NFR-013 must cite only the receiver.
- **ADR-009**: item 2 at `privacy.rs:118-131`. It proves only "unchanged and not stored"; reads of the account files are not observed.
- Cannot fail: `sweep_conversations.rs:89` (`assert_ne` after a 64-length check, against a 36-character UUID); `:67` (only echoes the requested kind).

## Lane B rows
- **SWP-015**: item 1 at `sweep_caches.rs:66`, with measured bytes, the `gc.*` audit order and no copies; item 2 at `:210-236`; item 3 at `:126-151`. Master switches and restart at `:275`.
- **SWP-016**: `pressure.rs:84`. Pressure is set by a threshold above the measured free bytes, and the pass starts on cadence. Free bytes are read from `/` through `SystemSource` (`cache/pass.rs:125-135`), not from the cache's volume.
- **SWP-019**: item 1, the budget half, at `pressure.rs:195-207`; the low-priority half is **B1**. Item 2 at `pressure.rs:152-187`, with a real QUEUED Traffic job. The yield is observed only at `before:"discovery"`, not between units.
- **SWP-023**: `pressure.rs:40`. The order `once, used, heavy` differs from creation and path order, and the held-open candidate is excluded.
- **R-012**: item 1 at `:219-222,250-253`; item 2 at `:255-265`.
- **R-020**: item 1 at `pressure.rs:216`, through walk counters; item 2 at `pressure.rs:152`. Weak check: `pressure.rs:200-203` is vacuous on an empty list.

## Lane C rows
- **SAFE-010**: `sweep_safety.rs:72` (git crash and hang) and `:120` (unreadable state, missing identity).
- **SAFE-012**: item 1 at `:72`; item 2 at `:159`; item 3 at `:326` (the crash is an SQL edit to a stopped daemon).
- **NFR-026**: `:159`, two passes only.
- **ADR-008**: item 1 at `:72,:120` (Worktree-scoped); item 3 from the existing NFR-015 tests.
- **MET-030**: item 2 at `:218-238`; item 1 is **B2**.
- **MET-019, SWP-020**: `:254`; `before` is independently measured (`:262-278`), and estimated lines at `:305`. SWP-020 item 3 at `sweep_safety/docker.rs:19`. Near-vacuous: `:300`, because scan-only writes no `measured` row.
- Fault injection: a fixture git, `chmod` and marker removal only; no test-only product branch.

## Joint rows
- **SWP-013**: item 1 at `sweep_safety.rs:254` and the existing AT-SWP-01/04/05 tests, plus `sweep_conversations.rs:57`; item 2 from the existing AT-SWP-15 and AT-SWP-19 tests; item 3 at `sweep_safety.rs:207`.
- **SWP-001**: **B4**.
- **MTR-012**: Worktree, conversation and cache are exact. Browser is a lower bound only (`sweep_browsers.rs:246`) and records removed bytes as `before` with `after` 0 (`browser/delete.rs:76-81`).
- **G-05**: per-kind tests above plus the existing process, browser and Worktree tests.
- **DEC-015**: the existing AT-SWP-05/06 tests plus `sweep_conversations.rs:57`.
- **MTR-010**: the existing `sweep_worktrees.rs:459`, `sweep_browsers` `at_swp_03_…` and `meter_quality_footprint_…` tests. No gap.

## DoD checks
- Ownership is PROVEN from births only. A conversation record is addressed by `/.vol/<dev>/<ino>` (`births/conversation.rs:95-109`), and its format is checked before delete (`conversation/facts.rs:154-160`). Cache ownership is a time-window inference over the birth's run (`cache/observe.rs:289-294`).
- No archive or Undo: one `remove_file` (`conversation/delete.rs:184`).
- Both kinds call `safety::validate`, `outcomes::revalidation` and `outcomes::reclaimed` with re-measured `after` bytes.
- Gates are scan-only, the kind switch and Governor OFF (`guards.rs:56-62`; `sweep_caches.rs:275`).
- `conversation_records` holds metadata only (`sweep_conversations.rs:82-89`).
- File ownership follows contract.md per the lanes' changeSet receipts.

## Follow-ups
- On restart, conversation `resume` (`conversation/delete.rs:224-238`) and cache `transition(resumed)` (`cache/delete.rs:195`) skip `outcomes::revalidation`.
- `docker/pass/prune.rs:37` records `proceed` before its switch check.
- Hang fixture: `rig.rs:76` uses `sleep 300`, which would be orphaned if the bounded kill ever failed.
- The new `ARC_SWEEP_CACHE_TRACE_FILE` seam (`cache/trace.rs:21`) is not listed in contract.md, and contract (a) still says `--arc-record` carries the transcript path.
- The Codex, INFERRED and UNKNOWN record paths have unit tests only. The scheduled 24 h conversation pass is not tested.
- No `sweep metrics` assertion exists for the cache kind.
- Browser and project reclaim is not before/after.
