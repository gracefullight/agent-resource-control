# QA: phase-2 vendor adapters, lane snapshot

Snapshot: commit 47ca4aa5, tree e04173fd, which holds task-1 to task-4 on
baseline bce7aa05 (tree 7f968a60). Read-only review against SRS §5.3-§5.6,
the goal's per-adapter contract and contract.md. No product file changed.

## Runs

- `cargo build -p arc-daemon`, then
  `cargo test -p arc-cli --test vendor_lane_a --test vendor_lane_b --test vendor_lane_c`:
  - lane_a 7/7 in 2.61 s; lane_b 9/9 in 2.88 s; lane_c 10/10 in 3.61 s.
  - Each binary is under 15 s.
- Without a prebuilt daemon, lane_a fails 0/7 at `plugins_daemon.rs:26`
  (build-order precondition, not a defect).
- 500 lines: every changed `.rs` file is at most 499 lines.
- Fixture rules hold (`vendor_lane_support/mod.rs`): cleared env,
  temporary HOME, explicit PATH, 60 s watchdog (`mod.rs:357`), kill on
  drop, polls of observed state only, no `#[ignore]`.
- Docs were rechecked on 2026-11-27 (oma-search). DeepSeek
  `docs/tool-execution-pipeline.md` and `docs/subsystems/tools.md` exist
  and document the `tools/pre-execute` waterfall, `{kind:'deny', reason}`
  and "Arguments cannot be rewritten". Every other cited claim holds,
  except the ones listed under D1-D4.

## Blocking findings

- **B1 (task-3).** `vendors/deepseek_harness/plugin.mjs:21` takes the
  session from `exec.agent?.id`. `docs/subsystems/tools.md` documents
  `agent` but no `agent.id` or session id.
  - The fixture host invents it (`deepseek_host.mjs:30`).
  - With the documented `ToolExecution`, `session_id` is undefined, so
    `guard::managed_form` emits no `--arc-event`.
  - So VND-009 items 1-2 for DeepSeek Harness are proven only with an
    undocumented field.
  - Fix: key on the documented `callId` alone, or cite a documented
    session id.
- **B2 (task-3).** Kiro documents no tool-call id (kiro.dev/docs/hooks/types).
  - `tests/vendor_lane_b/kiro.rs:72-85` proves the duplicate case only
    after injecting `tool_use_id`.
  - The documented payload gives an unkeyed managed command
    (test `kiro.rs:70`; `vendors/kiro.rs:27-29`).
  - VND-009 items 1-2 for Kiro have no documented-path proof.
  - Fix: name a documented key, or record Kiro under VND-009 'Remaining:'.
- **B3 (task-5, integration).** VND-002 item 2 and VND-005 item 2 (Codex):
  no lane owns Codex, and the snapshot has no Codex user-plus-workspace
  install/uninstall test.
  - `binary/hooks_install.rs:67-77` covers only claude and cursor.
  - `plugins_cli/override_warning.rs:128-173` checks Codex at user scope,
    by value, not byte for byte.
  - Fix: add a built-arcctl Codex round trip in both scopes.
- **B4 (task-5).** These rows are open in the snapshot:
  - AT-PLG-01 item 3 and G-03 item 1: no 11-vendor single-daemon test.
    `plugins_single_daemon/composition.rs:20-26` still has 3 vendors.
  - AT-PLG-01 items 1-2, DEC-002 item 2 and ADR-001 item 1: all eight
    `descriptors/vendors/*.rs` are still the documented, unsupported
    descriptors. For example, `opencode.rs` still says "no rewrite".
  - Planned wave-3 work; none can be Complete from this snapshot.

## Assertions that cannot fail

- **A1.** `vendor_lane_c/vendors.rs:307-310` sets stderr to `stub-err\n`
  before `assert_unchanged`, so `!queued` always holds and "nothing
  waited" is vacuous.
- **A2.** Stub-count checks around hook-only calls. `hooks run` never
  starts `cargo`, and no fixture runs the vendor's command after the
  answer:
  - lane_b `common.rs:123,134` (switch OFF, fail-open);
  - "a denial starts nothing" in `kiro.rs:65`, `command_code.rs:90` and
    `deepseek_harness.rs:120`;
  - lane_a `common.rs:224` and the stub part of `:265`.
  - "A denied command has zero starts" is therefore asserted, not tested.
    Only the job counts in those lines can fail.
- **A3.** For Antigravity, `assert_no_raw_ids` on `TOOL_CALL`
  (`vendor_lane_a/common.rs:296`) is vacuous. Its event never carries that
  string (`antigravity.rs:56-60`).
- **A4 (task-1).** `downgrade.rs:249-251` resolves
  `adapterless::without_adapter` (`adapterless.rs:21-26`), a stripped
  synthetic descriptor. The AT-PLG-04 "adapterless" case no longer depends
  on any shipped descriptor.

## Per-vendor review (follow-ups unless marked)

| Vendor | Install/scopes | Answer | Identity | Notes |
|---|---|---|---|---|
| qwen-code | user+ws, json_hooks | updatedInput + allow (docs: prompt kept) | session+tool_use_id | ok |
| grok-build | ARC-owned `hooks/arc.json` | updatedInput, no decision | camelCase ids | D1 |
| antigravity | `arc-hook` named entry | allow+overwrite CommandLine | stepIdx+Cwd+cmd | D2 |
| kiro | own `arc-guard.json` | exit 2, deny on stderr | B2 | launch ok |
| command-code | settings entry | permissionDecision deny | documented ids | launch ok |
| deepseek-harness | home cordis.patch.yml, user only | `{kind:'deny',reason}` | B1 | D3 |
| pi | own `.ts`, both scopes | mutates `event.input.command` | toolCallId+session | ok |
| opencode | own `.ts`, both scopes | mutates `event.command` | per process and object | D4, F3 |

- **D1 (task-2).** `$GROK_HOME/hooks` is not documented. The docs define
  `GROK_HOME` only as the config directory.
- **D2 (task-2).** The hooks page has no literal `allow`+`overwrite`
  example; only the shallow merge is documented.
- **D3 (task-3).** The home layer `$DSH_HOME/cordis.patch.yml` is
  documented (publish.md). Inserting a plugin by absolute path is
  documented only for overlays (basic/index.md). DEC-021 item 2 must cite
  this as an inference. `ToolExecution` has no cwd, so the plugin uses
  `process.cwd()`.
- **D4 (task-4).** Every OpenCode example uses `Plugin.define`. The
  plain-object fallback (`opencode/plugin.ts:11-14`) is not documented.
- **F1 (task-5).** `json_hooks/tests.rs:162-181`: when settings did not
  exist before install, uninstall leaves `{"hooks":{"PreToolUse":[]}}`.
  - This affects Qwen and Command Code.
  - Lane A/B byte identity is proven only from existing settings.
  - VND-005 item 2 must state this.
- **F2 (task-3).** Lane B never scans the database for raw ids and never
  checks `vendor_ext` attribution (lane A does, at `common.rs:237-257`).
  Kiro has no raw-id check at all.
- **F3 (task-4).** OpenCode duplicates are proven only by re-running hooks
  on the same event object (`opencode_host.ts:36-43`). A real re-emitted
  event becomes a new job. The OpenCode raw-id scan is skipped
  (`vendors.rs:72`).
- **F4 (task-4).** `extension/runtime.js` `arcAsk` has no timeout; a hung
  arcctl hangs the tool call (DeepSeek's plugin bounds it at 30 s).
- **F5.** Override-scan coverage:
  - Grok reads only `arc.json`, and Antigravity only `arc-hook`.
  - Kiro and DeepSeek always report no overriding hook.
  - No new-vendor test reports an overriding hook.
- **F6.** Lane A runs the rewrite, dedupe, switch-OFF and fail-open
  journeys from the user-scope hook only. Workspace scope is covered by the
  round trip.
- **F7.** Every lane names `'<arcctl>' hook-exec ...`, not
  `arcctl exec -- <argv>`; Lane B falls back to `exec --` only for argv
  the hook route refuses. closing.md should record hook-exec as the
  managed route.
- **F8 (task-5).** AT-PLG-04 items 1-2 are restated as the goal allows.
  Item 3 ("eight adapterless vendors") covers no vendor once the
  descriptors are promoted.
- **F9 (task-3).** `deepseek_harness.rs:54-56` runs bun without
  `--no-install` (only `node:` imports).
- Actor-reported, not reproduced: a `json_hooks` entry with a JSON number
  is not recognised as ARC's.

## Rows at this snapshot

- VND-002: open. Item 2 blocked by B3; item 3 has lane tests (DeepSeek
  user scope only, as documented).
- VND-005: open. Item 2 is blocked by B3; see F1.
- VND-009: open. Blocked by B1 and B2; see F3.
- AT-PLG-01: open. Item 1 is blocked by B4 and D3; item 2 by B4; item 3
  by B4.
- DEC-002 item 2 and ADR-001 item 1: open (B4).
- DEC-021 item 2: needs D3. DEC-024 item 1: open (B4).
- G-03 item 1: open (B4).
- AT-PLG-04: items 1-2 restated; see A4 and F8.

Skills: oma-qa, oma-search.
