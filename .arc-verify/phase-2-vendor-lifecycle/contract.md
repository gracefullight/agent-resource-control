# Phase 2 vendor lifecycle — contract seam (wave 1)

Rows VND-007, VND-014, VND-008, VND-010, AT-PLG-03, VND-011, VND-012,
VND-015; scope: each vendor ARC installs into (claude-code, codex, cursor),
SRS L462-L470 and §5.5. No new crate, dependency, test target or migration.

## Names

- Switch (`arc-ipc/src/plugins/switch.rs`): capability `plugins.switch.v1`,
  lock `.plugins-switch-v1`; read-only `plugins.switch.v1.get {vendor}` →
  `PluginSwitchState {vendor, enabled, revision, updated_at_ms?}`; the only
  mutation `plugins.switch.v1.set {vendor, enabled}` → `PluginSwitchMutation
  {vendor, before, after, changed, switch}`. `SWITCHABLE` = the three
  adapters (others: `PLUGINS_SWITCH_NO_ADAPTER`); errors `_UNAVAILABLE`,
  `_WRITE_UNCERTAIN`; hook read budget 250 ms incl. connect.
- Info (`plugins/info.rs`): capability `plugins.catalogue.info.v1`, lock
  `.plugins-catalogue-info-v1`. Request `CatalogueRequest.catalogue_info:
  Some(true)` (absent by default); reply `AdapterDescriptor.info?:
  CatalogueInfo {summary, vendor_os[], arc_tested_os[],
  permission_description, call_to_action {kind: install_command|no_adapter,
  text}}`. Name = existing `display_name`. Default reply byte-identical.
- Health (`plugins/health.rs`): `HealthReport {schema_version 1, scope
  user|workspace, vendors[3]}`; `VendorHealth {vendor, health, probe_job_id,
  override_warnings}`; `HealthState` pass | fail {failed_step, reason, fix}
  | not_installed | off;
  `OverrideWarning {vendor, settings_file, arc_position, overriding_position}`
  (1-based, overriding > arc) is reused by `plugins list`.
- TS: `plugins.generated.ts`, `plugins-wire.json` (switch, info, health
  samples) regenerated.
- Daemon: switch ops go first to `plugins_switch_dispatch::dispatch` (stub
  `UNSUPPORTED_CAPABILITY`); its `enabled_field` feeds `Context.enabled` →
  `downgrade::resolve(descriptor, detections, enabled)`. `catalogue_info`
  requests are refused while `plugins_dispatch::info_advertisement()` is
  empty; `descriptors::catalogue_info` (stub `None`).
- CLI: `arcctl plugins enable|disable <vendor>` → `plugins/switch.rs`;
  `plugins health [--json] [--project <dir>]` → `plugins/health.rs`;
  `plugins/override_scan.rs`; vendor args claude|claude-code, codex, cursor,
  others refused with the valid list. `hooks install --dry-run` →
  `agent_hooks/install_notice.rs::before_install` (stub: dry run refused,
  non-zero, nothing written). `hooks::run` calls `vendor_gate::gate(vendor,
  bytes)` once before observe and dispatch (stub `None` = proceed;
  `Some(code)` = pass-through already written). Recognisers now
  `pub(crate)`, unchanged: `MARKER`, `owned_group`/`owned_entry`,
  `settings_path`, `read_identity`, `identity_path`, `Identity` in
  `hooks::{claude,codex,cursor}::installer`; Lane B keeps their signatures.
- Desktop: `plugins_switch_set {request}` → `bridge/plugin_switch.rs`
  (stub: unsupported, no connect); `plugins_list {catalogue_info?}`; client
  `pluginsSwitchSet`, `pluginsList({catalogueInfo})`; view slots
  `PluginsVendorSwitch`, `PluginsCatalogueInfo` (render nothing).

## Decisions

1. Storage: `policy_states` row `plugins.<vendor-id>.enabled`
   (`switch::storage_key`); missing row = ON at revision 0; governor
   switch pattern, one `policy.changed` audit row. No migration or pin.
2. Switch only for the three adapters; the eight others get a
   `no_adapter` call to action that is a statement, never an install
   command and never an ARC-tested OS (validated in `CatalogueInfo`).
3. `vendor_os` (fact table) ≠ `arc_tested_os` (macOS for adapters, else empty).
4. Health has `off` (switch OFF, not probed); runs only recognised ARC
   entries, prints no other entry, starts no daemon.
5. Override warning only where the closing.md vendor fact table documents
   that a later PreToolUse hook on the same tool can replace ARC's input;
   positions only; ARC never reorders. `list --json` stdout stays the
   record; warnings go to stderr as JSON lines.
6. Lock sidecar: after any install, no `.arc-*.tmp` remains, no lock is
   held, and the flock sidecar equals its pre-install state or a successful
   install's state (deleting it would reintroduce the unlink race).
7. Exact restore covers the settings file, the identity sidecar and
   Cursor's lock-owner state, restored together to the earlier consistent
   pair, which keeps retries safe.
8. Cancel evidence is a pair: built-binary SIGINT/SIGTERM while the test
   holds the vendor lock, plus an in-window signal via the existing
   `cfg(test)` checkpoint hooks; the write-and-verify window is masked by
   `sigprocmask`, then rollback, non-zero exit. No new test-only branch.
9. Consent = explicit `hooks install` after the notice; no prompt, no
   system scope.
10. Fabricated cases fix `enabled` once, so `catalogue-cases.json` never
    changes; served-record tests normalise `enabled`.

## Seam tests (behaviour that exists and stays true)

- A: binary `plugin_switch::seam_three_installed_hooks_rewrite_with_the_switch_at_its_on_default`
  (real daemon); registered_commands `plugin_switch::plugin_switch_registered_command_does_not_query_an_unadvertised_peer`.
- B: binary `install_consent::seam_user_install_writes_nothing_under_the_fixture_system_root`.
- C: plugins_descriptors `catalogue_info::seam_default_catalogue_reply_decodes_with_the_protocol_1_decoder`.
- Contract: arc-ipc `plugins::switch::tests::*`, `plugins::tests::catalogue_info_*`,
  `plugins::tests::health_report_*`; arcctl `vendor_argument_tests::*`; Bun
  client cases in both case modules.

## Ownership (one owner per file per wave; `/**` = new files there too)

| Wave | Owner | Files |
|---|---|---|
| 1 | contract | every file this task created or changed |
| 2 | frozen | arc-cli hooks.rs, main.rs, plugins.rs, tests/binary.rs; arc-daemon connection.rs, capability_advertisement.rs, plugins/mod.rs; arc-ipc plugins.rs, plugins/switch.rs; arc-storage lib.rs; desktop src-tauri lib.rs, commands.rs, commands/plugins.rs, bridge.rs, tests/daemon_bridge.rs, tests/registered_commands.rs; src/bridge/client.ts, types.ts; every *.test.ts; Cargo.toml, Cargo.lock, bun.lock, migrations, closing.md, traceability.md, contract.md |
| 2 | Lane A | arc-storage plugin_switch.rs, audit.rs, policy.rs; arc-daemon plugins_switch_dispatch.rs, policy_dispatch.rs, db_worker.rs, db_worker/**, resource_audit.rs, retention.rs, tests/memory_pressure.rs, tests/memory_pressure/**; arc-cli hooks/vendor_gate.rs(/**), plugins/switch.rs(/**), tests/binary/plugin_switch.rs(/**); desktop src-tauri bridge/plugin_switch.rs, tests/*_support/plugin_switch.rs; src/bridge/plugin-switch-contract.ts; src/plugins/plugins-view.tsx, plugins-messages.ts, plugins-read-state.ts, plugins-vendor-switch.tsx, plugins-switch-messages.ts; tests/fixtures/plugins-cases.ts, plugins-switch-cases.ts |
| 2 | Lane B | arc-cli agent_hooks/install_notice.rs(/**), agent_hooks/{claude,codex,cursor}.rs and {claude,codex,cursor}/**; tests/binary/install_consent.rs, install_transaction.rs (each /**), hooks_install.rs, installer_hardening.rs; tests/agent_hooks_claude.rs, agent_hooks_cursor.rs, tests/fixtures/agent_hooks/** (others read only) |
| 2 | Lane C | arc-ipc plugins/{descriptor,report,health,info,typescript,tests}.rs; plugins.generated.ts, plugins-wire.json, src/bridge/plugins-contract.ts; arc-daemon plugins_dispatch.rs, plugins_advertisement.rs, plugins/downgrade.rs, plugins/descriptors/**, tests/plugins_descriptors.rs, tests/plugins_descriptors/**; arc-cli plugins/{health,override_scan,render}.rs(/**), tests/plugins_cli.rs, tests/plugins_cli/**; desktop src-tauri bridge/plugins.rs, tests/*_support/plugins.rs; src/plugins/plugins-catalogue-info.tsx, plugins-catalogue-messages.ts; tests/fixtures/plugins-catalogue-info-cases.ts |
| 3 | integration | closing.md, traceability.md, any repair |
| 3 | QA | .arc-verify/phase-2-vendor-lifecycle/qa.md |

Every existing Bun test file is frozen; lanes add cases only in their case
modules.
