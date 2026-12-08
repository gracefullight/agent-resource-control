# Switch catalogue: independent QA (task-6)

Reviewed snapshot: HEAD 5361a5eb (tree 85e1add3) = task-1, task-2 (B1 repair), task-3, task-4 and task-5 over 3066fde3. Attempt 1 reviewed d4e13ab6 and was not accepted; attempt 3 fixes attempt 2's citations for the same snapshot. I read test bodies against closing.md, contract.md and the SRS; ran no tests. "Pass" means a runner pass cited in the task reviews: binary 165/165 (14.53 s), setup_lifecycle 11/11 (14.01 s), sweep_global_off 5/5 (13.68 s), Bun 549/0. Test names, abbreviated:
- A = `arc-cli --test binary switch_catalogue::lane_a_switches_on_the_user_job_path`
- BM = `--test setup_lifecycle login_items::meter::*`; BS = `login_items::startup::startup_switches_drive_launchctl_disable_enable_and_refusals_roll_back`
- MP = `arc-cli --test pressure_alerts meter_paused::meter_enabled_off_a_critical_reading_still_holds_a_new_job_and_normal_admits_it`
- CK/CC = `arc-daemon --test sweep_global_off` `l624_master_off_holds_every_remaining_kind_and_cleanup_summaries_follow_their_switch` / `l624_master_off_keeps_an_inactive_owned_cache_and_on_removes_it`
- CT = arc-storage `learning::catalogue_tests`; DT = dashboard.test.ts "switch catalogue keys"; RC = `arc-desktop --test registered_commands`

## Shared rules (S1-S7)
- **S1-S3 (all eight keys):** CT asserts default ON at revision 0, refusal of a stale revision with no audit row, and exactly one `policy.changed` row per change, with none for a no-op (catalogue_tests.rs:96-146). This runs at the storage seam the daemon route calls. Lane tests repeat revisions 1/2 and one row per change through built arcctl (e.g. MP: revision 1 and `policy_changes` = 1). No lane test sends a stale revision through `arcctl switch set` (non-blocking).
- **S4:** traffic.rs:47-48; detect.rs:116; governor_off.rs:104,126 (holder permit ACTIVE; `release` asserts the holder's own exit 3, rig.rs:346-360); login_items_startup.rs:171-177; login_items_meter.rs:178,206; master_kinds.rs:86-93.
- **S5-S7:** DT runs test.each over the eight keys: ack-then-commit, rollback with cause (LOGIN_ITEM_* for startup.*), CONFLICT restore. It also asserts no textbox, spinbutton, combobox or slider, no "Not available" text, and the five locked rules still shown as text (dashboard.test.ts:1316-1440).
- **Fixtures:** cleared env, temp HOME, explicit PATH, socket and an ARC_LAUNCHCTL stub (fixture.rs:87-101; policy_daemon.rs:137,164). No account LaunchAgents or launchctl domain. Waits poll observed state under a 60 s watchdog. Children are `Owned` and killed on drop.

## Rows
| Row | Named tests | Verdict |
|---|---|---|
| traffic.enabled | A/traffic.rs, CT, DT | Items 1-5 asserted. OFF: Build, Test and Lint complete under a full budget with 0 permits and UNRESERVED, meter_rows 1, and argv/cwd/env/streams/status equal to running without ARC. ON: the next job queues, then gets a permit. OK |
| traffic.detect_build, traffic.detect_test, traffic.detect_lint | A/detect.rs, CT, DT | Items 1-5 asserted. `classify` returns UNKNOWN/DETECTION_DISABLED_BY_SWITCH, also after `bun run` refinement. exec, hook-exec and the installed Claude hook give UNKNOWN/OBSERVE with 0 queue entries and 0 permits. The other two classes queue, then get a permit. ON restores the class (detect.rs:124-134). OK |
| §7.3 L622 | A/governor_off.rs:101-135 | Items 1-2 asserted. exec and hook-exec, for every class: UNRESERVED, 0 permits, run equal to the baseline. Installed hook (Claude for Build/Lint, Codex for Test) via `Rig::tool_call`: the hook starts no stub (rig.rs:172-176), stdout is empty (pass-through), exactly one start over the call (rig.rs:187), and no row in jobs, queue, permits, governor_jobs or sessions. B1 resolved. OK |
| §7.3 L625 | A/governor_off.rs:41-87 | Items 1-2 asserted: Claude Code and Codex hooks exit 0 with empty stdout, the hook starts nothing, one start, ARC tables unchanged, including after SessionStart. Resumed, both rewrite again. B1 resolved. Item 3 (Windows/Linux) is EXTERNAL, so Blocked is correct |
| meter.enabled | BM (2), MP, meter.test.ts "Meter measurement paused" | Items 2-5 asserted, each OFF check with an ON positive control. Item 3 (MP): OFF, then Critical is still read, a new `arcctl exec cargo build` is QUEUED with a `wait/memory_pressure` decision and 0 permits, and Normal admits it on 1 permit with the stub's exit 7. B2 resolved. MP's passing run is not in the runner evidence I reviewed. OK, pending the final runner check |
| startup.daemon | BS, login_items.rs seam, CT, DT | Items 2-5 asserted: `disable`/`enable gui/<uid>/dev.arc.daemon` through the stub, daemon and job stay alive, LOGIN_ITEM_REFUSED keeps revision 2 with no audit row, `setup status` reports the item. The plist now carries ARC_LAUNCHCTL (setup_lifecycle/rig.rs:223). Item 6 is EXTERNAL. Blocked is correct |
| startup.desktop | same | Items 2-5 asserted: exact plist, no bootstrap at install, uninstall boots out and removes it, status, launchctl argv, rollback. Item 6 is EXTERNAL. Blocked is correct |
| notifications.cleanup | CK (cleanup_summaries.rs), `cleanup_summary::tests`, RC, dashboard "Cleanup summary view" | Items 2-4 asserted. Typed read equals the arcctl JSON, measured bytes equal metric growth, nothing-to-delete and scan-only passes add nothing, OFF still counts `gc.*` without a summary. RC now carries a stored, non-empty summary over the bridge (switch_catalogue.rs:66-97). Item 5 is EXTERNAL. Blocked is correct |
| governor.enabled | A, CK, CC, governor.test.ts G02-G05 | Items 2 and 4 via L622/L625 (now able to fail), item 3 via L624. OK |
| §7.3 L624 | CK, CC | Items 1-4 asserted. Browser, process, conversation, docker and cache each show gate "governor off", 0 deleted, no new `gc.delete.started`, no row in DELETING, files and container intact, no TERM, no destructive engine call. After ON, each deletes and records one summary. OK |
| §15.5 governor.enabled master | A (first pause reaches revision 1, governor_off.rs:80), CK, G02-G05, DT | Items 1-3 OK |

## Blocking findings
None for this snapshot. History:
- **B1 (task-2):** the `rig.run(command) == baseline` assertions after `rig.hook` could not fail. Repaired by `Rig::tool_call`.
- **B2 (task-3):** meter.enabled item 3 had no test. Covered by MP (task-5).

## Assertions that cannot fail (non-blocking; a stronger check covers each item)
- governor_off.rs:50,123 `ran == baseline` after an empty pass-through: `runs` is the event's own `command`, so this repeats the baseline run. The empty-stdout and starts-unchanged checks carry the item.
- rig.rs:187 `starts + 1` always holds once `run` starts the stub.
- meter_paused.rs:100-107 "no Meter sample while paused": the stub exits at once, so even with metering ON a sample may never land. Item 2 is carried by BM.
- master_kinds.rs:120: no summary change while OFF does not isolate the master switch, because cleanup is also OFF and 0 were deleted.

## Non-blocking gaps (verified present)
- **task-2:**
  - arc-storage jobs/traffic/admission.rs:167 returns the detect-OFF bypass before `evidence.verify` (:179) and the hook duplicate check (:181), like `Decision::Bypass` (:175). A duplicate delivery is untested.
  - traffic.enabled is tested on exec (Build, Lint) and hook-exec (Test), with no installed-hook run (traffic.rs:32-36).
  - exec/governor.rs is at the 500-line limit.
- **task-3:**
  - Process attribution, the TRF-016 reservation raise and raw retention pause while OFF.
  - The `meter trend` paused line is unit-tested only.
  - `setup install` ignores a stored startup.daemon OFF.
  - The 800 ms launchctl call runs inside an IMMEDIATE tx.
- **task-4:**
  - The Settings GC group has no held line (only sweeper-switches-panel.tsx:45).
  - `record_pass` may count resumed deletes.
  - The target root sweep_global_off.rs was edited outside the ownership glob.
- **Durations:** binary 14.53 s and setup_lifecycle 14.01 s are near the 15 s limit. pressure_alerts' added MP time is not in my evidence.

Skill: oma-qa.
