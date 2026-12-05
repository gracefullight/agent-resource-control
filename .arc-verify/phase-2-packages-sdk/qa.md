# Phase 2 packages and SDK: independent QA (task-6)

Snapshot: commit a8b3dd1d (tree 9da689cb) on base 42e28388. It holds the
contract (task-1), Lane A task-2 attempt 3, Lane B task-3 attempt 4, Lane
C task-4 attempt 4, and task-5's attempt-2 closing.md and traceability.md.
It replaces attempt 2 (a9873080). Read-only, against SRS L362-L374,
L458, L468, L471, L472, AT-PLG-02 and contract.md. QA ran nothing; lane
reviews report a passing AV integration check, which QA did not see. Paths
are under `crates/arc-cli/` unless rooted.

## Production-path tests per HOST item

Each: built arcctl, the installed package or hook, a real daemon.

**VND-003 items 1-2, all seven vendors covered**
- claude-code, qwen-code, antigravity: `vendor_packages_a`
  `<vendor>::vnd_003_<vendor>_package_generates_installs_..._undo_restores`.
  - qwen-code: the extension format has no documented hook. Governance is
    instruction-driven: the test runs the command named in the installed
    context file (`qwen_code.rs` `instructed`).
- pi, opencode, deepseek-harness: `vendor_lane_b`
  `package_<vendor>::vnd_003_<vendor>_..._byte_exact_undo`.
- codex: `codex_package` `at_plg_02_*` and `r_002_*`, plus `plugin_update`
  `marketplace::vnd_016_a_user_codex_marketplace_is_restored_byte_for_byte`.

**VND-016 item 1:** `plugin_update`, 11 `vnd_016_*` tests plus the seam test.
- Six refusals in `refusals.rs`. Each byte-snapshots `~/.codex` and
  `~/.agents` and expects one new `security.denied` row.
- `apply.rs:36`: the signed install.
- `apply.rs:123`: a write fails after a published file and the journal
  restores it.
- New `interrupt.rs:192`: SIGINT or SIGTERM after built arcctl has
  published the changed skill. The process is held at its next stderr
  progress write. It asserts exit 1, the `written:` line, the restore
  message and a byte-identical profile and marketplace.
- `interrupt.rs:238`: a cancel at the lock writes nothing.

**VND-017 item 1:** `vendor_packages_b`, five `vnd_017_community_*` tests: a
bun host, an SDK-only adapter, built `arcctl plugins envelope` and a real
daemon. The arc-ipc test `sdk_contract_is_current_without_writing` checks
the TypeScript types for drift. The types are used by `envelope.rs`
(`decode_envelope`, `AdapterPreExecutionResult`), so that test can fail.

**VND-013:** its only item is EXTERNAL, so no HOST test is due. It is
Blocked under rule B in traceability.md.

## Checks

- **Documented keys:** each module cites official docs: code.claude.com
  (plugins-reference, plugin-marketplaces, settings), QwenLM extensions,
  antigravity.google build-plugins, docs.pi.dev packages, opencode.ai
  plugins and deepseek-ai/deepseek-harness. The test key sets are written
  independently of production code; `claude_code/tests.rs:32` feeds each
  Lane A validator an undocumented key.
- **Claude internal state:** the install writes only
  `extraKnownMarketplaces.arc-local` and `enabledPlugins["arc@arc-local"]`.
  `vendor_packages_a/claude_code.rs:191-194` asserts that `~/.claude/plugins`
  is absent.
- **Double hook:** `PLUGINS_INSTALL_HOOK_PRESENT` is tested for all six
  non-codex vendors. The reverse order, `hooks install` after a package,
  is not refused (follow-up).
- **Community attribution:** `vendor`, `vendor_codex` and `vendor_ext` stay
  NULL (`vendor_lane_support/community.rs:169-177`). No migration was added
  (no arc-storage diff). Official ids are refused at three points, and
  each can now fail on its own:
  - `envelope.rs` `answer`, by the new test at `envelope/tests.rs:105`;
  - arc-ipc `sdk.rs:105-106,130`;
  - the CLI parser, `plugins.rs:152-154`.
- **Manifest and signature:** written beside the package, including for
  `--out` and `--package` with a trailing `/` (`signed.rs` `beside`).
- **Six refusals:** a tampered file, a wrong checksum, a missing
  signature, a bad signature, `key_unknown` (the subject is the
  `--trusted-keys` file) and `path_escape` (absolute, `..`, nested `..`,
  symlink). All are checked before any write.
- **Fixtures:** `env_clear`, temporary HOME, explicit PATH, LLVM
  forwarding, 60 s watchdog, group kill on drop (`Owned`), `Held` unlocks
  on drop; `interrupt.rs` polls observed state and never sleeps.
- **AT-PLG-02:** unchanged. `codex::files()` is unchanged (codex.rs only
  adds `is_earlier_package` and `written`), and `codex_package` changes
  only its refusal vendor list (`cursor`, `kiro`).
- **Descriptors:** no descriptor file changed; none exceeds `contract-test`.

## Attempt-2 findings in this snapshot

- Assertion that could not fail at `envelope/tests.rs:52-53` (official ids
  refused by two guards): fixed by task-3. `answer` now holds the guard,
  and `the_entry_point_refuses_an_official_id_by_itself` fails if that
  guard is removed.
- Vacuous restore at the old `apply.rs:152`: fixed by task-4. Its
  replacement, `interrupt.rs:192`, signals after a published write.
- Switch OFF could not be told apart from fail-open: fixed. `adapter.ts`
  `lastOutcome` is asserted `answered` for switch OFF and daemon down,
  `fail-open` with arcctl removed, and null with no adapter.
- Blockers 1-2 against task-5 in closing.md were partly repaired, but the
  lane changes above made new lines stale (see Blockers).

## Blockers

1. **task-5**, stale test name. `docs/requirements/closing.md:3771` and
   `docs/requirements/traceability.md:727` cite
   `apply::vnd_016_an_interrupted_update_restores_the_previous_bytes`. No
   such test exists in this snapshot; it moved to `interrupt.rs`.
   closing.md describes it as the lock-wait cancel, which is now a
   different test.
   - Fix: cite
     `interrupt::vnd_016_an_interrupted_update_restores_the_previous_bytes`
     ("signal after the changed skill is published inside the journal
     window; profile restored byte for byte").
   - Also cite
     `interrupt::vnd_016_a_cancel_while_waiting_for_the_package_lock_writes_nothing`
     ("cancel at the lock, nothing written").
2. **task-5**, closing.md statements that are false for this snapshot:
   - `:4234` says "the ten `vnd_016` tests"; there are 11 plus the seam
     test. Re-measure the duration at `:4242` (`plugin_update` 11) for 12
     tests.
   - `:4300-4302` lists "switch OFF and fail-open look alike" as a
     follow-up. It is fixed and tested (see above); drop it.
   - `:4256-4257` and `:4287` say qa.md reviewed `55e04064`. This file
     reviews a8b3dd1d; cite that commit.
   - `:4283-4285`: also cite `interrupt.rs:192` for built-binary restore.

## Assertions that cannot fail

- `tests/plugin_update/interrupt.rs:207-211`: `stderr.queued() == filled`
  holds by construction, because arcctl cannot add bytes to a pipe the
  test filled. Its message claims more than it shows. The test's
  fail-capable checks are the published-bytes wait, the `written:` line,
  and `fixture.state() == before`. Fix: remove it, or reword the message
  as "pipe still full".
- `envelope/tests.rs:52-53` are now redundant rather than blind: each
  guard has its own test (above, and arc-ipc `envelopes_decode_strictly`).
- Attempt-1 items stay fixed (envelope switch test, `key.rs` panic, qwen
  context step, seeded Undo checks, codex marketplace layouts).

## Production-path gaps

None for any HOST item above. The qwen-code hook step does not apply,
because the format documents no hook. Antigravity runs its hook with the
project, not the plugin root, as cwd (follow-up).

## Follow-ups (non-blocking)

- VND-017 cases repeat the official steps inline, not via one shared table.
- Daemon: no `plugins.update.v1` capability advertised; the refusal route
  has no peer or role check (`operations_capability.rs:81-82`); no
  downgrade check or update file-size cap.
- An update pauses in its window while stderr is not read.
- `apply.rs:123` requires a non-root euid. `signed/tests.rs:349`
  (`dist/..`) depends on the current directory.
- If ARC added a whole container and the file was later edited,
  uninstall leaves it empty; user data is kept.
