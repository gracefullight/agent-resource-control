# Phase 5 install/release: independent QA (task-6)

Snapshot: commit 30a873cd (tree be109935), merged task-1..task-4 over base 59376024. Read-only vs SRS lines in closing.md and contract.md. QA ran no tests; pass evidence is the runner integrationCheck (setup_lifecycle 4/4, release_integrity 6/6, power_capability 5/5, Bun 529/0).

## Rows: HOST items and asserting tests
- **NFR-016** 1-2, 4: `setup_lifecycle::nfr_016_install_uninstall_round_trip_keeps_every_non_arc_byte_and_running_jobs`. After install then uninstall, the HOME snapshot is byte-equal incl. other-product hooks; Cursor hooks byte-equal after install. Item 3: existing `install_transaction::at_plg_03_*` (2 tests).
- **§7.4** 1-5 (NFR-016, DEC-023), same round trip:
  launchctl log = `[bootstrap gui/<uid> <plist>, bootout gui/<uid>/dev.arc.daemon]`, no sudo/system; socket, anchor, setup-state gone, no database/sidecar name left; `exec` child alive after uninstall, exits 0; project/browser/transcript byte-equal; diagnostic has no HOME/root path, argv secret, conversation, "cargo" or '/'; second uninstall no-op.
- **DEC-023**:
  - 1-2: `dec_023_consent_precedes_the_first_write_and_refusals_write_nothing`. No TTY, declined pty prompt (notice before `[y/N]`), `--dry-run`: root byte-equal.
  - 4, 5, 7, 10, 11 (round trip): binaries byte-equal to built, bundle copied, exact plist, database exists, meter sequence ≥1, `policy windows` [], inventory 0.
  - 8: existing `plugin_switch::vnd_014_*` and `plugins_detection`. 9: existing `agent_hooks_cursor`. 12: §7.4.
- **R-019**:
  - 1-3: `r_019_least_privilege_for_the_flag_and_a_refusing_launchctl_and_a_failed_bootout_rerun`. Exact `least_privilege` JSON (flag, launchctl_refused) from `setup status --json` and `status --json`; no plist after refusal; failed bootout named, re-run completes.
  - 4: lifecycle.test.ts "least-privilege banner (R-019)": en/ko for both causes, role=status, recovery `<code>`, none in full/not_installed/failed read.
- **NFR-024**:
  - 1, 6, 8, 9: `release_manifest_round_trip_lists_every_artifact_and_verifies_signed`. listed paths = on-disk files with sha256/size/version/protocol_major/kind; 7 adapters; 3 version sources; lockfile digests; SBOM components; test-key signature.
  - 2-5, 7: `release_verify_refuses_each_case_naming_the_file_and_exiting_non_zero`. 16 cases, each non-zero with `RELEASE_VERIFY_REFUSED (<reason>): <path>`, re-verifies after undo.
  - 5, 8 at generation: `release_manifest_refuses_split_versions_and_incomplete_releases_writing_nothing`.
  - 11: dec_023 test, malformed-manifest refusal before the notice with the root byte-equal.
  - 10: **no test** (B3).
- **NFR-028**:
  - 1-2: arc-platform `power::tests::the_native_reader_returns_a_valid_state_on_this_host` and `unsupported_is_never_zero_and_holds_follow_the_reading`.
  - 3: `adr_012_status_json_advertises_macos_resource_controls_and_the_native_power_sample` (`meter power` from the production daemon).
  - 4: `nfr_028_battery_and_thermal_samples_hold_growth_pause_exploration_and_record_the_reason`: every decision has `power_reason`, window 1, exploration `refused` with reason, 0 explored.
  - 5: `nfr_028_an_ac_sample_grows_and_explores_as_before`. 6: `nfr_028_learning_off_freezes_the_power_input`.
- **ADR-012**:
  - 1-2: adr_012 test: exact macOS JSON (unsupported, unsupported, partial, supported); `status` = `daemon status`.
  - 3: meter.test.ts: "Not supported", no meter or progressbar, no `0%`; en and ko.
  - 4: `resource_control::tests::the_reply_names_every_control_and_never_a_partial_hard_limit`.
- **G-10**:
  - 1-2: `plugins_list_serves_install_routes_for_all_eleven_vendors`: 11 ids; one local `arcctl plugins install <id>` uncited; one primary first; https url+citation on non-local; all `not_submitted`; marketplace-primary = claude-code, antigravity, pi; text listing.
  - 3: dashboard.test.ts "G-10 install routes": en/ko, `<code>`, no link and one button.
  - 4: docs/install.md. 5: B3/B4. 6: no row changed in this snapshot.
- **R-017**: 1, 3: same routes test plus `install_routes::tests::every_vendor_has_a_local_fallback_and_cited_official_routes_only`. 2: B4.
- **G-08**: existing `phase0_targets` nfr_001/003/005, `bounded` native_probe…, `registered_commands` nfr_006 (all present); item 7 depends on NFR-028.
- **NFR-017**: existing `resident_contract_holds_until_sigterm`, `daemon_bridge` records_exit_zero / daemon_survives_desktop_exit, desktop `lifecycle` close_request… / reopen…, `sweep_headless` headless_sweeper_journey… (all present).

## Blocking defects
- **B1 (task-2)**: `crates/arc-cli/tests/setup_lifecycle.rs:142-150`. The uninstall consent refusals run only with nothing installed. `remove_login_service` returns early without a plist (`setup/uninstall.rs`), so `launchctl_calls().is_empty()` and the snapshot check cannot fail. §7.4 item 1 ("same consent") is unproven. Fix: after install, run `setup uninstall` (no TTY, no `--yes`) and `interactive("n", &["setup","uninstall"])`; assert non-zero, notice before `[y/N]`, `snapshot(rig.root())` unchanged, launchctl log still `[bootstrap …]`.
- **B2 (task-4)**: `crates/arc-platform/src/power.rs:102-108`. The macOS block never constrains `low_power_mode`, so NFR-028 item 2 (Low Power Mode read through the OS API) cannot fail. Fix: `assert_ne!(reading.low_power_mode, LowPowerMode::Unsupported)` there, and `assert_ne!(power["low_power_mode"], "unsupported")` at `crates/arc-cli/tests/power_capability.rs:100-106`.
- **B3 (task-7, already known)**: NFR-024 item 10. No permission disclosure in release metadata, no test.
- **B4 (task-7, already known)**: the advertised `arcctl plugins install <vendor>` refuses cursor, grok-build, kiro and command-code (PLUGINS_PACKAGE_UNSUPPORTED_VENDOR) and lacks `--scope`. `release_integrity/routes.rs:93-117` runs `--scope user` for the 7 packaged vendors only, so G-10 item 5 / R-017 item 2 are unproven as advertised.

## Assertions that cannot fail (non-blocking unless listed above)
- `power_capability.rs:72-79`: off macOS `expected` is the value itself (live on this host).
- `power_capability.rs:96-99` and `power.rs:99-101`: conditional battery checks; the no-battery path of `power/macos.rs` is never run, "absent, never 0" is proven on the type only.
- `nfr_028_learning_off…`: windows=0/explorations=0 hold for any OFF run; only `power_reason IS NULL` (vs the ON test) discriminates.

## Follow-ups
- Lane C fixture also fixes memory Normal, swap/disk 0 (Phase 4 constants) plus tuning/env; power is the only new injected input. LPM and critical holds: unit tests only.
- Lockfile refusal compares manifest pin vs release SBOM.json, not a drifted source lockfile; per-file version/protocol_major are manifest-internal; completeness negatives omit SBOM, INSTALL, COMPATIBILITY.
- No `setup install --manifest` success test; round trip covers one package vendor, not a hook-only vendor.
- `setup/daemon.rs:226-238` `managed_jobs()` counts children of any host process named `arcctl`.
- Round trip removes the account's real instance anchor (`setup_lifecycle.rs:327`), as other daemon tests do.
- `setup_lifecycle/rig.rs:162-164` polls state with `sleep 0.01`; writer subshell may orphan if `sh` is killed.
- Citations not re-verified: Cursor citation reportedly redirects; Qwen route URL is a third-party gallery.
- Ownership: no file has two owners. Outside the table: Lane B new `plugins/render/install_routes.rs` + 4 expectation files (exception); Lane C `source.rs`, `meter_failure_fixture.rs`, `policy_fixture.rs`, `worker_tests.rs` (recovery note).
- Lines: `db_worker/tests.rs` 500, `connection.rs` 485; `dashboard.test.ts` 2,902 (test file, exemption for the runner).
- FIXTURES held: `env_clear` (`fixtures/policy_daemon.rs:137,164,235,270`), temp HOME; launchctl stub on every setup call (`setup_lifecycle/rig.rs:118,142`), plist under temp HOME; loopback only; kill-on-drop (`power_capability/rig.rs:60-67`); fixture removed on drop.
