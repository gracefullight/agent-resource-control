# Phase 2 vendor lifecycle — independent QA (task-6)

Snapshot reviewed: commit `4142d35c` (tree `2696cfdc`), i.e. task-1 plus the
task-2, task-3 and task-4 deliveries over baseline `8f8592d3` (tree
`f87d0257`). Read-only against SRS L462-L470, §5.5, AT-PLG-03 L3067-L3072,
the goal's FIXTURES rules and contract.md. Pass evidence is the runner's
integration logs `2026-11-26T21-55-32-728Z` (Rust, on these deliveries) and
`2026-11-26T21-23-53-866Z` (desktop and Bun). My own runs: `cargo test -p
arc-cli --test binary install_consent::` 5 passed and `install_transaction::`
4 passed (each ~0.2 s); `plugin_switch::` could not start here (sandbox
`PermissionDenied` on the shared fixture lock, arc-daemon tests/support/mod.rs:39),
which is not a product defect.

## HOST item → covering test (all three vendors unless noted)

Binary = `arc-cli --test binary`; cli = `arc-cli --test plugins_cli`.

| Row / item | Test | Path |
|---|---|---|
| VND-007 1, 2 | binary `plugin_switch::vnd_014_{cursor,claude_code,codex}_off_passes_through_unchanged_*` | built arcctl disable, recorded hook via /bin/sh, real daemon; SQLite counts of every table and `Recent` jobs unchanged |
| VND-014 1, 2 | same three tests; desktop `daemon_bridge plugin_switch::plugin_switch_registered_bridge_changes_one_vendor_through_the_real_daemon`; Bun `plugins-switch-cases.ts` | built arcctl and registered bridge, real daemon |
| VND-008 1 | binary `install_consent::vnd_008_notice_precedes_the_first_write_while_the_installer_waits_at_the_held_lock`, `vnd_008_dry_run_prints_the_notice_and_writes_nothing` | built arcctl, test-held lock |
| VND-008 2 | binary `install_consent::vnd_008_system_global_and_managed_scopes_are_rejected` (the real guarantee); `vnd_008_no_install_dry_run_or_failed_install_writes_a_system_or_global_path` | built arcctl |
| VND-010 1 | binary `install_transaction::vnd_010_post_write_verification_failure_restores_the_previous_pair`, `vnd_010_concurrent_change_between_snapshot_and_commit_restores_the_previous_pair` | in-process installer through the `cfg(test)` checkpoint wrappers, not built arcctl |
| AT-PLG-03 1, 2 | binary `install_transaction::at_plg_03_sigint_and_sigterm_at_the_held_lock_leave_the_previous_bytes` (built arcctl) + `at_plg_03_a_real_signal_in_the_masked_window_restores_the_previous_pair` (in-process, `pthread_kill`) | contract Decision 8 pair |
| VND-011 1 | cli `catalogue_info_cli::plugins_list_json_and_text_show_catalogue_info_for_all_eleven_vendors`; plugins_descriptors `catalogue_info::served_catalogue_info_is_the_rust_info_for_all_eleven_vendors`, `protocol_1_peer_receives_the_old_catalogue_shape_while_info_is_advertised`; Bun `plugins-catalogue-info-cases.ts` | built arcctl and daemon |
| VND-012 1 | cli `health::health_passes_each_installed_hook_and_reports_an_absent_one_not_installed`, `health::health_without_a_running_daemon_fails_with_a_reason_and_runs_nothing` | built arcctl, installed hook, real daemon |
| VND-015 1 | cli `override_warning::override_warning_appears_for_a_later_hook_on_the_same_tool_and_not_otherwise` | built arcctl list and health |
| VND-015 2 | cli `override_warning::install_and_uninstall_keep_the_order_of_the_users_other_hooks` | built arcctl install/uninstall |

All of these are `ok` in the runner logs. Fixture rules hold in the tests I
read: cleared environment, temporary HOME, explicit PATH, explicit socket and
database paths, LLVM_PROFILE_FILE forwarded, kill-on-drop children, 60 s
watchdogs, no `#[ignore]`. I found no `sleep` in any new test. The waits are
`yield_now` spins on observed state (install_consent/fixture.rs:262,282) and
`sleep_until` the recorder's own back-off (resource_audit_tests.rs:97), all
under 60 s watchdogs. No new test-only product branch: the checkpoint entry
points are the existing `#[cfg(test)]` wrappers (claude.rs:140, codex.rs:56,
cursor.rs:53), which pass closures into the same `configure_inner` that
production runs.

## Blocking

- Verification contract, not a selected row. Owner: task-5. The test at
  crates/arc-daemon/tests/plugins_detection/full.rs:103
  (`full::vnd_001_item_29_arcctl_json_is_the_daemon_record_for_its_working_directory`)
  fails in the full run and again alone (log L2309-L2332). arcctl now
  negotiates catalogue info, so `descriptor.info` appears in its JSON but
  not in the daemon's default record. `cargo test --workspace` cannot pass
  on this snapshot.
- I found no production-path gap for any selected HOST item.

## Assertions that cannot fail

1. bypass.rs:218 compares `event.tool_input.command` with "cargo build",
   which the test itself set at bypass.rs:28. bypass.rs:219 reruns the same
   source through the same `vendor_shell` as the baseline and never uses
   the hook's output. VND-007 item 1 really rests on bypass.rs:205-215
   (pass-through status, empty stdout, stub not started) and item 2 on
   bypass.rs:223-224.
2. The VND-008 item 2 system-root snapshot still holds:
   install_consent.rs:110,166,251,266 and the seam test cannot fail. No
   installer reads `ARC_PLUGINS_SYSTEM_ROOT`; paths resolve only from HOME,
   `CLAUDE_CONFIG_DIR`, `CODEX_HOME` or `--workspace`. The real guarantee is
   the scope rejection at install_consent.rs:274.
3. The AT-PLG-03 lock-held finding still holds: install_transaction.rs:197
   signals before any write, so it cannot catch a rollback defect. In-window
   restore is proven only in-process through `pthread_kill`
   (install_transaction.rs:165). `pthread_sigmask` masks only the installing
   thread.
4. catalogue_info_cli.rs:31 `display_name == vendor_id.display_name()`
   repeats a check `decode_report` already enforces (descriptor.rs:175).

## Follow-ups (non-blocking)

- VND-010 item 1 evidence is in-process only, not built arcctl. The fault
  sits between snapshot and commit, and the existing checkpoint is the only
  place a test can hold the installer there without a test-only branch.
  Owner: task-3.
- Lane C still has no health `off` test, though health.rs:142 implements
  it. Owner: task-5.
- The Cursor pass-through exits 1 (vendor_gate.rs:47-52), cited only in a
  code comment. The vendor fact table documents no exit-status semantics.
  Owner: task-5 (closing.md).
- The override warning fires for all three vendors, but the fact table
  documents no rule that a later hook replaces ARC's input (contract
  Decision 5). Owner: task-5.
- `vendor_os` comes from page reads cited in info.rs:5-22, because the fact
  table has no OS column. ARC-tested OS (macOS) is kept separate. The eight
  non-adapters get a statement, not an install command; no unimplemented
  support is claimed.
- The probe takes its one new job as the difference of two `Recent` reads
  (probe.rs:248-262), so a concurrent job can cause a false fail. Each probe
  also leaves a real job, with no label, in the user's history.
- Gate latency is printed only through `eprintln!` (bypass.rs:312) and
  appears in no log, so the added PreToolUse cost is still unmeasured.
- The Claude SessionStart re-ON check (bypass.rs:265) passes if any of 5
  attempts records.
- The resource_audit repair test drives `Recorder` with a `DbClient`
  directly, not the daemon's meter loop.
- Lane B: Claude and Codex journal the settings file only after
  `write_with` returns `Ok`, so a publish followed by an `Err` leaves the
  pair inconsistent. `Box::leak` at transaction.rs:196.

## Row summary for this snapshot

VND-007, VND-014, VND-008, VND-011, VND-012 and VND-015: every HOST item maps
to a passing test that runs built arcctl, the installed hook or the bridge
against the daemon. VND-010: item 1 is covered in-process only. AT-PLG-03:
covered by the Decision 8 pair. VND-010 and VND-011 item 2 are EXTERNAL and
not reviewed.
