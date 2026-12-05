# Phase 2 vendor adapters — contract seam (wave 1)

Base tree 7f968a60 (HEAD bce7aa05). This is a seam only: no lane behaviour
and no descriptor value changes. Rows: VND-002, VND-005, VND-009,
AT-PLG-01, DEC-002, DEC-021, DEC-024, G-03, ADR-001 (nine; the goal's "ten"
is a miscount). AT-PLG-04 items 1-2 are restated only.

## Registry (`arc-cli/src/agent_hooks/registry.rs`)

`hooks::Vendor` has 11 variants in `VendorId::ALL` order. `Vendor::adapter()`
is the only vendor table. Shared code calls `VendorAdapter` and never
matches on a vendor: hooks.rs run, install and configure, event.rs,
usage_fields, session_key, vendor_gate, install_notice, trust_review,
client_role, launcher, plugins.rs, plugins/health(+probe), override_scan.
The trait defaults are the not-yet-supported adapter.

- `id`
- `alias` (at most one)
- `spelling` (Pause and Undo lines)
- `documented_scopes`: `DocumentedScope {workspace, paths}`, checked
  before `configure`
- `settings_path`: trust review
- `notice(NoticeRequest) -> NoticeFacts`: Files, Runs, Also, Can see,
  Can change, Can block
- `configure(action, scope, workspace, ctx) -> Result<(), InstallError>`:
  `NotYetSupported(VendorId)` or `Refused`
- `observe`
- `handle`, and `handle_verified` (cfg(test))
- `wire_response`
- `no_answer_exit`, `switch_off_exit` (switch OFF pass-through)
- `identity_tag`: event and session domain tag
- `session_id`
- `usage_capability`
- `rewritten_command_pointer`
- `hook_settings`, `hook_vocabulary`, `scan_hook -> HookScan`: health
  and override scan
- `probe_event`
- `launcher -> LauncherSpec{vendor}`

Claude Code, Codex and Cursor are thin wrappers in `registry/existing.rs`
and `existing_notice.rs`, which delegate to the unchanged modules. A stub
install, uninstall or dry run prints `ADAPTER_NOT_YET_SUPPORTED` naming the
vendor and `arcctl launch <id>`, exits 1 and writes nothing. A stub `hooks
run` passes the event through: no output, exit 0.

**Spellings.** The canonical spelling is the wire id. `claude` remains the
alias of `claude-code`; `codex` and `cursor` are their wire ids. The same
set works for `hooks install|uninstall|run`, `plugins enable|disable|package`
and `launch`. `registry::spellings()` lists it in every unknown-vendor
error: `claude, claude-code, codex, cursor, antigravity, grok-build, kiro,
qwen-code, deepseek-harness, pi, command-code, opencode`.

## Shared pieces

- `agent_hooks/json_hooks/` is lifted from codex and leaves the codex,
  claude and cursor copies byte-unchanged. `JsonHookSpec {id,
  command_suffix, marker, entries_path, entry}` with `configure`,
  `hook_command`, `identity_path`, `read_identity`, `owned_entry` and
  `installed_command`. It provides the identity sidecar, lock, journal
  rollback and ambiguity refusal. A lane supplies the path, the entry
  shape and the response mapper.
- `event::restored_input(raw, command) -> Box<RawValue>` preserves the
  original tool-input lexemes.
- `registry::hook_scan::scan(settings, (key, tool), recogniser)`.
- **Byte identity.** The installers re-encode JSON canonically (sorted
  keys, 2-space indent, trailing newline), so byte-exact install and
  uninstall holds for files already in that form. The seam proves this
  for Claude Code. A file in any other form is equal by value only, as
  before. Lanes state their fixture form.
- arc-ipc: `usage::Vendor` covers the 11 ids, with `ALL`,
  `from_vendor_id` and `vendor_id`. `AGENT_EXECUTABLES` adds agy, grok,
  kiro-cli, qwen, dsh, pi, cmd/command-code and opencode.
  `switch::SWITCHABLE = VendorId::ALL`, so health reports 11 entries.
  `plugins.generated.ts` and `plugins-wire.json` were regenerated, and the
  desktop fixtures derive from them.
- arc-storage, expand-only: main migration `0014_eleven_vendors` adds a
  nullable `jobs.vendor_ext` CHECK holding the 8 new ids, exclusive with
  `vendor` and `vendor_codex`. The interval store goes v5→v6, with
  `attribution_interval_cpu.vendor` widened to 11. Pins and upgrade tests
  are updated.
- arc-daemon: `descriptors/vendors/<vendor>.rs` holds today's
  descriptors, unchanged. `documented.rs` has no vendor coupling. The
  descriptor and AT-PLG-04 tests are lane-invariant caps.
  `catalogue-cases.json` is unchanged.
- Harness, contract-owned: `arc-cli/tests/vendor_lane_support/`
  - `Lane::start` gives a real daemon, a temporary HOME, the cargo stub
    and a git project.
  - Cleared-env `shell`, `run_hook` with stdin from a file, `spawn` with
    streams to files, `hold_build_permit`, `queued`, `jobs` and `sqlite`.
  - `Stub` records argv, cwd, env, streams and exit 7.
  - `assert_unchanged`, `snapshot`, `bun()` (fails with an actionable
    message), `eventually` (60 s), and
    `existing_hook::{drive_installed_claude_code_hook, event_key}`.
- Seams:
  `vendor_lane_{a,b,c}::seam::lane_{a,b,c}_harness_drives_an_existing_installed_hook`
  each run in about 0.35 s. Lane C also runs bun from its explicit path.

## Ownership, one writer per file per wave

- **Wave 1:** this task.
- **Wave 2:** a lane writes only its own files.
  - Lane A: `agent_hooks/vendors/{qwen_code,grok_build,antigravity}.rs`,
    `vendors/<vendor>/`, `tests/vendor_lane_a.rs` and `tests/vendor_lane_a/`.
  - Lane B: `vendors/{kiro,command_code,deepseek_harness}.rs` with their
    directories, and `tests/vendor_lane_b*`.
  - Lane C: `vendors/{pi,opencode}.rs` with their directories, any
    generated-extension writer under `vendors/`, and `tests/vendor_lane_c*`.
  - A lane needing a shared change reports it to the Chief.
- **Wave 3:** integration owns every other file, including:
  - daemon `descriptors/vendors/*.rs`
  - `catalogue-cases.json`, the desktop fixtures and the generated TS
  - `registry.rs`, `json_hooks/`, `vendor_lane_support/`
  - `closing.md` and `traceability.md`

  QA owns `qa.md` only.

## Rules

- **Tested range.** An adapter whose events were never recorded from a
  real vendor binary carries no tested range (Codex precedent). It
  resolves to Observe with its reason, and its contract-tested hook paths
  stay contract-test. Kiro, Command Code and DeepSeek Harness never
  declare `command.rewrite`, and no mode is Managed.
- **Counts.** The nine rows are now 4 Partial (VND-002, VND-005,
  DEC-024, ADR-001) and 5 Pending. If 7 reach Complete and DEC-021 and
  DEC-024 reach Blocked, Phase 2 goes from 25/4/9/5 to 32/0/4/7 of 43.
  Phase 0 stays 22/1/0/17 of 40 and Phase 1 67/2/0/2 of 71.
- **Integration test.**
  `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`
  extends the VND-006 composition.

## DeepSeek Harness evidence (Chief-checked; Lane B confirms)

The official repository is deepseek-ai/deepseek-harness, branch master.

- `docs/tool-execution-pipeline.md` and `docs/subsystems/tools.md`
  document the Cordis `'tools/pre-execute'(exec, next) => PreToolDecision`
  waterfall with `{kind:'deny', reason}` and `ctx.tools.guard`. They state
  "Arguments cannot be rewritten", so DeepSeek Harness is a Guard vendor,
  never Rewrite.
- `docs/cli-help.md` documents `dsh plugin --profile <name> add <pkg>`
  (under `$DSH_HOME/profiles/<name>`) and a per-run `--patch <path>`.
- No project-scope file is documented, so the stub declares only the
  user (profile) scope.

## Follow-ups (not seam defects)

- The daemon `plugins/descriptors/info.rs` still spells install commands
  as `_ => "cursor"` for non-Claude, non-Codex vendors. The promoter must
  route it.
- The storage `usage_summary/v2` reports the 8 new vendors only under the
  negotiated codex vocabulary; otherwise they show as `none`, as Codex did
  before negotiation.
- Kiro's version-gated `updatedInput` (CLI 3.4.0+) is not used.
- `plugins enable` no longer refuses any registered vendor. The CLI's
  `PLUGINS_SWITCH_NO_ADAPTER` path is now unreachable but kept.
