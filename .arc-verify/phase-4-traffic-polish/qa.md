# Phase 4 traffic polish: QA (task-6)

Snapshot 44d4ff34, tree 1ae9e2dc (task-2/3/4 repairs plus task-5 wiring; base a99630a0). Read-only review; I ran no tests ("asserts" = what the test code checks; execution evidence is the runner's). Checked: no new `*.test.ts`; no `#[ignore]`; changed non-test `.rs/.ts/.tsx` files are at most 500 lines; new tests clear the environment and poll observed state under 60 s watchdogs.

**Blockers: none in this snapshot.** Earlier blockers resolved:
- task-3: `claims/database.rs:62` now returns `None` when an `@` follows the first `/`. Tests: `claims/tests.rs:118-131`.
- task-5: `fair_head.rs:107` excludes `held_sequences`. Proven by `trf012_trf017_a_held_job_never_stalls_unrelated_jobs_queued_behind_it` (`head.rs:13`).

## TRF-020 (task-2), `arc-cli --test job_identity`
- `joiner_replays_the_twins_stdout_stderr_and_exit_status` (:114): exit 17; stdout = twin's; stderr = `JOINED` + twin's stderr; link `replayed`; spool `discarded`, dir removed; reasons `[coalesced]`.
- `joiner_starts_no_child_takes_no_permit_and_adds_no_learning_sample` (:148): starts `[test]`; joiner CANCELLED, 0 permits, not started.
- `..._source_tree_changed` (:183) and `..._spool_overflowed` (:197), both via `assert_fell_back_once` (:214): `JOIN_FALLBACK`; starts `[test,test]`; permits `[1,0,1]`; cause `tree_changed` or `spool_full`; reasons `[coalesced,cancelled]`.
- `an_interrupted_joiner_releases_its_link_and_the_twins_spool` (:293): no link; spool discarded; 1 start.
- `a_stdin_pipe_job_is_never_coalesced` (:331): `coalescible_io=0`, no link, 2 starts.
- Cannot fail: :178 repeats the `eventually` predicate at :167. :179 (joiner `samples==0`) holds for any job that never started. The "one learning sample" check reads `job_meter_summaries`, never `policy_learning_stats`.
- Follow-ups:
  - no TTY test;
  - no end-to-end test for the twin-crashed or restart fallback;
  - replay tested on 40 ASCII bytes only;
  - `replay.rs:160-161` writes stdout, then stderr, so `2>&1` interleaving is lost;
  - a SIGKILLed joiner, or a non-Cancelled error after `Joined` (`run/coalesce.rs:101`), leaks its link and the twin's spool.

## TRF-021 (task-2)
- `a_queued_check_is_superseded_by_a_newer_source_tree` (:355): exit 75; exact `SUPERSEDED` notice naming the newer job; last reason `superseded`; CANCELLED with 0 permits; starts `[test blocker,test]`.
- `a_running_check_is_never_superseded` (:388) and `a_tree_changed_fallback_never_supersedes_a_check_queued_for_the_current_tree` (:239): exit 17; no notice; no `superseded` row.
- Cannot fail on the daemon side: `a_queued_build_job_is_never_superseded` (:420). The CLI never fingerprints a Build (`exec/fingerprint.rs:39`); the daemon guard (`traffic/coalesce.rs:31`) is unreached.
- Follow-up (task-2): `newer_command` (`traffic/coalesce.rs:159-175`) does not filter `t2` by state. A user-cancelled newer job still supersedes; the notice names a replacement that never runs.
- Follow-up (task-5): `docs/managed-exec.md:240` still says each notice "is never written" until a later delivery.

## TRF-012 (task-3), `arc-cli --test admission_resources`
- `trf012_new_build_and_test_wait_under_high_disk_io_and_resume_when_it_drops` (`disk_io.rs:11`) injects only `ARC_DISK_IO_CONTROL`. It asserts:
  - the running Build stays RUNNING, exits 0 and gets no `disk_io_pressure` decision;
  - a new Test and a new Build each wait with `disk_io_pressure`, QUEUED, with 0 permits and 0 starts;
  - after the drop each starts once; permits BUILD/TEST/BUILD = 1; 3 admits.
- `head.rs:33-42`: a Lint queued behind a held Build runs.
- Units: `iokit_disk_io_counters_are_monotonic_across_two_reads_on_this_host` (`macos/disk_io.rs:251`); `disk_pressure.rs:67` (hysteresis; Unknown never holds).
- Cannot fail: `disk_io.rs:47-52` re-checks what `wait_decision` already proved at :18 and :34.
- Follow-up: `macos/disk_io.rs:79` calls `remove_var` in the multi-threaded daemon.

## TRF-017 (task-3)
- `trf017_port_database_and_simulator_collisions_...` (`collisions.rs:17`) asserts:
  - holder claims `port:5173`, `test_database:postgres://localhost:5432/app_test` and `device:<UDID>`;
  - 3 waiters QUEUED with `resource_conflict`, 0 permits, 0 starts, and one audit row each naming the kind, the redacted key and the holder;
  - the holders stay RUNNING;
  - after release each waiter starts once and every job holds 1 permit;
  - DB, WAL and arcctl output hold none of the 4 secrets.
- `trf017_distinct_claims_...` (`negatives.rs:19`): `go test -p`, `cargo test -p`, a Build with `DATABASE_URL` and a Lint claim nothing, start once; port 1025 runs while 1024 is held; 0 holds.
- `head.rs:18-31`: a claim-free Test and Lint run behind a port-held Test.
- Follow-ups:
  - `collisions.rs:113-114` releases both holders together (no per-holder grant shown);
  - `negatives.rs:45` reads `blocked` before any decision exists (:69-72 covers it);
  - `ports.rs:35-41` claims `--port` for any program (e.g. `psql`);
  - `devices.rs:110` claims `flutter -d chrome|macos`;
  - only `xcodebuild` devices tested end to end.

## NFR-020 (task-4)
- `contracts.test.ts:1143`: key, type and placeholder parity in both directions; Korean differs from English and contains Hangul unless allowlisted; resolver and English fallback (:1280-1317).
- `dashboard.test.ts:2286`: ko-KR and en-US renders; fr-FR fallback; a ko-KR leak scan of text and the aria-label, title, placeholder and alt attributes, with more than 80 Hangul strings (:2572, :2595); no language control (:2623).
- Tray: `bridge-client.test.ts:632` and `phase4_pressure_alerts.rs:105` (`tray_set_labels`).
- Follow-ups:
  - `sweeper-roots-settings.tsx:272` `placeholder="/Users/you/projects"` is a non-catalog literal the scan cannot catch;
  - the scan flags only 3-word English runs, in happy-path states;
  - native `set_text` (`lifecycle.rs:258`) is unexercised.

## NFR-019 (task-4)
- `governor.test.ts:1115`: OKLCH maths checked against references (:1167); text pairs at 4.5:1 (:1267); boundaries at 3:1 (switch track and thumb, `border-input`, focus ring; :1275); at most 3 exemptions, each with a reason (:1288); alpha blending (:1329); dark state equals light (:1226).
- Follow-ups: boundaries only against the page background; inactive `opacity-*` unmodelled (WCAG-exempt); derived, not rendered. Item 3 is EXTERNAL.

## NFR-027 (task-4)
- `stalled_subscriber_never_stalls_a_build_admission_and_is_closed_and_audited` (`bounded/stalled_subscriber.rs:176`, production 500 ms limit) asserts:
  - a stall counts only after `WouldBlock`;
  - a built `arcctl exec cargo build` job is BUILD, starts and exits 0;
  - every stall is closed;
  - `write_timeouts` equals the number of stalls;
  - one `ipc.connection.closed` row with `stalled_connection_closed` per stall.
- Follow-up: :240-242 proves only that a stall overlapped request-to-start; with no time bound, an admission that waited out the 500 ms limit also passes.

## notifications.critical_pressure (task-4)
- `arc-cli --test pressure_alerts` injects only `ARC_PRESSURE_CONTROL`:
  - :35 default ON at revision 0;
  - :84 one alert and one `pressure_alert` audit, deduplicated across a restart, then cleared under the same id;
  - :134 OFF records no alert and no audit; `policy.changed` is `[{1,0},{0,1}]`; ON records the next alert.
- Storage CAS `pressure_alerts.rs:194`; bridge `phase4_pressure_alerts.rs:47`; UI `meter.test.ts:872` and `dashboard.test.ts:1419` (acknowledgement, rollback, conflict).
- Follow-ups: no CAS conflict via arcctl; ON during Critical records nothing until the next transition. Item 3 is EXTERNAL.

## Rule check
- No running job is signalled (`collisions.rs:110`, `disk_io.rs:23`, `head.rs:44`).
- No second permit or start: fallback permits `[1,0,1]`; Lane B 1 permit per job; the joiner starts nothing.
- Ambiguous URLs, `booted` and non-port `-p` claim nothing; the false positives above are follow-ups.
- No credential reaches a row or arcctl output in the tested paths.
