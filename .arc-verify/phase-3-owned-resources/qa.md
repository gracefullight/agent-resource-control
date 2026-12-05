# QA: phase-3-owned-resources lane snapshot

Reviewed: commit b114e12e, tree 42d9d212: task-1 (2160446c), lanes task-2/3/4 and task-5 edits to `sweep_browsers.rs`, `sweep_browsers/lab.rs`, `sweep_processes.rs`. Read-only; no tests run. Paths under `crates/`.

Keys (`arc-cli/tests/`): `sweep_worktrees.rs` A05/06/07/09 `at_swp_NN_*`, Ay `younger_*`, Ac `live_cwd_*`, Al `second_lease_*`, As `scan_only_*`, Am `metrics_*`; `sweep_browsers.rs` B03/04/10/13, Bl `live_singleton_*`, Bd `dead_pid_*`, Bs `scan_only_*`; `sweep_processes.rs` C01g/e, C02, C14, Cl `second_lease_*`, Cu `unowned_*`, Cs `scan_only_*`, Ci `inert_pass_*`; S seam tests.

## Rows (item: test)
Lane A:
- SWP-009: 1 A05; 2 A06; 3 Ay
- SWP-010: 1-3 A05
- SWP-011: 1-2 A07
- SAFE-004: 1 A07; 2 A05
- SAFE-005: 1 A06; 2 A05; 3 `sweep_project scan::at_swp_15_*` (it covers AT-SWP-16)
- AT-SWP-05: 1-3 A05
- AT-SWP-06: 1-2 A06
- AT-SWP-07: 1-2 A07
- AT-SWP-09: 1 A09
- DEC-016: 1 A05; 2 A06
- ADR-007: 1 A05; 2 A06
- R-009: 1 A05; 2 A06, A07
- MET-021: 1 Am
- MET-011: 1 Am

Lane B:
- SWP-007: 1-3 B04
- SWP-008: 1-2 B03
- SWP-021: 1 Bl; 2 Bd
- SWP-022: 1 and 3 B13; 2 Bd
- AT-SWP-03: 1-2 B03
- AT-SWP-04: 1-3 B04
- AT-SWP-13: 1 B13
- SAFE-003: 1-2 B03
- DEC-017: 1 B04; 2 B03
- R-008: 1-2 B03
- MET-012: 1 B03
- MET-022: 1 B03
- SWP-018: 1-2 B10
- AT-SWP-10: 1-2 B10

Lane C:
- SWP-002: 1 C01g; 2 Cl
- SWP-003: 1 C02; 2 existing `protection::at_swp_18_*`; 3 Cl
- SWP-005: 1 and 3 C01g; **2 gap Q2**
- SWP-006: 1 C14; **2 gap Q2**
- AT-SWP-01: 1 and 3 C01g; **2 gap Q2**
- AT-SWP-02: 1 C02
- AT-SWP-14: 1 C14
- SAFE-014: 1 C02; 2 C02, Cu; 3 C14

Joint:
- SWP-004: 1 C14, Cu; 2 A06; 3 A06, B03, Cu
- SAFE-002: 1 C02, B13; 2 B13; 3 `at_swp_18_*`
- DEC-019: 1 C02; 2 B03; 3 A06, B03, Cu
- SWP-012: 1 A09; 2 A09, B10, Bd; 3 A09
- SAFE-006: 1-2 A09; 3 B10; 4 symlink half only (`protection::swp030_a_root_symlink_*`)
- R-011: 1 A09; 2 `swp030_a_root_symlink_*`, `swp030_restart_*`
- NFR-025: 1 A05, B04, C01g; 2 `at_swp_15_*`, `sweep_docker at_swp_19_*`
- SWP-017: 1-2 As, Bs, Cs (**1-2 gap Q1 for processes**); 3 S×3
- AT-SWP-11: 1-2 As, Bs, Cs (**2 gap Q1**)
- NFR-015: 1-2 A06, B03, Cu

EXTERNAL items not reviewed.

## Blocking
- **Q1 (task-4).** `arc-daemon/src/sweep/process/terminate.rs:296-349`: `resume()` sends SIGKILL to surviving DELETING rows without reading `owned::gate`. `send` checks only the Governor permit (`:158`). `descendants.rs:245-246` runs `resume` in every Mode::Sweep pass whose gate allows a scan, and RecordOnly allows one (`process.rs:155`). `reaper.rs:371` calls `sweep.begin` only for `Signal::Term`.
  - Effect: scan-only ON or `sweeper.processes` OFF after SIGTERM still lets a survivor be SIGKILLed.
  - Fix: read `owned::gate` before each KILL unit; unless Allowed, fail Protected(reason), send nothing.
  - Test: C01e with scan-only set after TERM: signals `["TERM"]`, burner alive.
  - Worktree (`worktree/remove.rs:117`) and browser (`browser/delete.rs:114-125,291`) resumes do re-read the gate.
- **Q2 (task-4).** C01e (`sweep_processes.rs:183-219`) never changes the recorded identity between TERM and KILL. It stays green if the pre-KILL re-verify (`terminate.rs:305-317`, `native.rs:173-177`) is removed. A UID mismatch is checked only in a unit test (`native.rs:258-260`).
  - Fix: after the first run, edit `resource_births.process_start_token` (or the UID), shift past the TERM grace, run again, and assert no KILL, `identity changed` and the burner alive.
- **Q4 (task-5).** At this snapshot `closing.md` already records SWP-005, SWP-006 and AT-SWP-01 as Blocked with items 1-3 passing, and SWP-017 and AT-SWP-11 as Complete, while Q1 and Q2 are open. Hold these rows until task-4 repairs Q1 and Q2.

Resolved since 196784cb (Q3):
- reason and identity on the destructive event: `sweep_processes.rs:128-134,153-159`, and `sweep_browsers/lab.rs` `verified_row` used at `sweep_browsers.rs:259`;
- B04 no longer sets `ARC_REAPER` (`sweep_browsers.rs:227`).

## Assertions that cannot fail
- `sweep_processes.rs:199-208`: as a check of the re-verify before KILL (Q2).
- `sweep_browsers.rs:486`: `a-profile.moved` keeps its files. No daemon code can reach the moved path.
- Format or fixed text only, never behaviour:
  - `sweep_processes.rs:101` (the session id is 64 characters);
  - `sweep_processes.rs:157` (`ends_with("|32")`);
  - `sweep_processes.rs:173` ("Permanent removal");
  - `sweep_browsers.rs:277-281` (the audit id is 32 characters).

## Follow-ups (not blocking)
Production-path gaps named by earlier reviews (still true at b114e12e):
- (a) follow-up, task-2/task-4: restart verifiers unit-tested only (`arc-daemon/src/sweep/worktree/tests.rs:91,127`, `sweep/process/recover.rs:173`); `sweep_worktrees.rs` and `sweep_processes.rs` have no restart test (`sweep_worktrees.rs:282-306` is A09's swap); Lane B's is B10.
- (b) follow-up, task-2: owner lease stays ACTIVE after the child exits (`arc-daemon/tests/managed_exec/reaper_safety.rs:155`).
- (c) follow-up, task-1: births recorded only on exit: `arc-cli/src/exec/births.rs:71` spawned() only captures; `:102` exited() sends every claim.
- (d) follow-up, runner/task-5: an earlier review named the arcctl cadence test as flaky. QA ran no tests at b114e12e, so this is neither confirmed nor resolved here.
- (e) follow-up, task-3: personal browser stopped at `sweep_browsers.rs:211-212` without an alive check after the sweep.

Other:
- task-2: locked Worktree (`worktree/pass.rs:108`, `remove.rs:86`) untested; second leases are SQL inserts (`sweep_worktrees.rs:300,383`; task-4 `sweep_processes.rs:291-295`); restart records estimate as reclaimed (`worktree/remove.rs:283-285`); footprint omits live rows not DISCOVERED/ELIGIBLE (`worktree/store.rs:149-153`); `ARC_GIT_PATH` not in contract.md.
- task-3: reclaimed = staged size before purge; purge `remove_dir_all` unpermitted (`browser/remove.rs:138-142`); footprint sums gone non-VERIFIED rows (`browser/store.rs:295-303`); Bd: dead PID, never reused; post-termination re-check failure (`browser/delete.rs:192-197`) untested; no Edge/Firefox root test (`facts.rs:29-30`); macOS only, 499 lines (`sweep_browsers.rs:21-29`).
- task-4: ATTESTED via DB edit (`sweep_processes/cases.rs:112-115`); C02 has no positive control; no cadence or managed-exec sweep-mode (no `ARC_REAPER`) termination test (`reaper/sweep_mode.rs`); `resume`: Gone→VERIFIED without empty-group check (`terminate.rs:305-318`); verify/kill killpg race (`native.rs:173-187`); "older" = executable mtime/inode change, no version compare (`native.rs:103-121`); `orphaned_group_exists` scans all processes per tick (`native.rs:89-98`); Ci `"0|0"` (`cases.rs:169-175`) can't see writer admission; every managed exec writes rows (registry always on).
- task-1: `REASONS` (`arc-ipc/src/sweep/owned.rs:43`) lacks 'governor off', 'sweeper off', 'scan only', 'interrupted' (used at `terminate.rs:194,240-242`, `browser/recover.rs:79`).

## DoD and gating
- No delete without PROVEN: A `worktree/pass.rs` order, rechecked `remove.rs:117-136` (A06); B reused folder UNKNOWN, kept (B03); C birth identity (Cu, C14).
- Kept: main Worktree byte for byte under each switch and `daemon pause` (A07); personal cookies, History, Local State (B03).
- Reclaimed bytes and `gc.*` audit rows: A05, B04, C01g.
- Gates: `owned::gate` = Governor, `sweeper.enabled`, scan-only, kind switch (except Q1). start_guard: A `remove.rs:168,189`; B `delete.rs:233`, `remove.rs:105`; C ReaperTerm/Kill `terminate.rs:158`.
- Ledger: CLAIMED→REVALIDATED→DELETING→VERIFIED/FAILED; restart verifiers: see (a).
- Fixtures: `env_clear`, temp HOME, explicit PATH, `instrumentation::forward`, kill on drop, dir removed, 60 s watchdogs, no `#[ignore]`, only sleeps: 5-10 ms state polls.

## Ownership
`git diff 2160446c 42d9d212` stays in lane files per contract.md, except `managed_exec/reaper_safety.rs` (task-2, accepted), 5 lines of `reaper/terminate.rs` (task-4, signature unchanged), task-5's three test files (wave 3). No violations.
