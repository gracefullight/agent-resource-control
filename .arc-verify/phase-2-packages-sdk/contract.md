# Phase 2 packages and SDK: contract seam (wave 1)

Base tree f99ca113 (HEAD 42e28388). This is a seam only: no lane behaviour, and
no test asserts a stub value. Rows: VND-003 items 1-2, VND-016 item 1 and
VND-017 item 1. Scope statements: closing.md, "Other Phase 2 rows".

## Commands (`arc-cli/src/plugins.rs`)

- `arcctl plugins package <vendor> --out DIR [--with-manifest]`. Without
  the flag the behaviour is unchanged.
- `arcctl plugins install <vendor> --scope user|workspace [--workspace DIR] [--package DIR] [--dry-run]`.
  With no `--package`, the format generates the package itself.
- `arcctl plugins uninstall <vendor> --scope user|workspace [--workspace DIR] [--dry-run]`
- `arcctl plugins update <vendor> --package DIR --trusted-keys FILE --scope user|workspace [--workspace DIR] [--dry-run]`
- `arcctl plugins envelope --adapter <community-id>`: a
  ToolExecutionEnvelope as JSON on stdin, an AdapterPreExecutionResult as
  JSON on stdout. The id is never an official id or alias
  (`sdk::is_community_adapter_id`).

Scope flags copy `hooks install`; vendors parse through `hooks::registry`.

## Package registry (`plugins/package/registry.rs`)

`PackageFormat`: `vendor`, `files()`, `validate(files)`, `install_root`,
`settings(.., root) -> Vec<SettingsEdit>`, `notice`, `preflight`,
`is_earlier_package`, `written`. `PackageFile = (String, Vec<u8>)`.

- Codex is registered unchanged: `codex::files()` bytes and the
  `plugins package codex` stdout stay identical (unit test
  `codex_is_registered_unchanged_and_hook_only_vendors_are_not`).
- The other six vendors are stubs. Each prints `PACKAGE_NOT_YET_SUPPORTED`,
  exits 1 and writes nothing.
- cursor, grok-build, kiro and command-code are unregistered.
  `PLUGINS_PACKAGE_UNSUPPORTED_VENDOR` names `arcctl hooks install <id>`.

## Install core (`plugins/package/install_core.rs` + `install_core/`), frozen in wave 2

The core is implemented and unit-tested now. Lanes request changes through
the Chief, and task-5 applies them. It reuses:

- `install_notice` layout. The notice prints "ARC package install notice
  for X (S scope). Nothing has been written yet.", then Files, Runs on each
  tool call, Can see, Can change, Pause (`plugins disable`) and Undo.
- `trust_review::review_target`. It reviews the root and every settings
  path and refuses with `UNTRUSTED_ADAPTER`. The root's `plugins.install.v1`
  record is sent once, and a dry run records nothing.
- The `install_notice/transaction.rs` Journal, for the masked window and
  byte-exact rollback.

On success it prints `Undo: arcctl plugins uninstall <id> --scope ...` and
`Next step: arcctl plugins health`.

- An occupied root is refused (`PLUGINS_INSTALL_PRESENT`).
- Uninstall removes only a tree that passes `validate`. It reverts edits
  through `SettingsEdit::uninstall`, where `None` deletes ARC's file. After
  the commit it prunes empty dirs up to the scope base (workspace or HOME).
- `hook_conflict(vendor, scope, ws)` refuses with
  `PLUGINS_INSTALL_HOOK_PRESENT`, naming `arcctl hooks uninstall <id>`. A
  lane calls it from `preflight`, or proves one job instead.

## SDK (VND-017)

`arc-ipc/src/plugins/sdk.rs` holds `ToolExecutionEnvelope` and
`AdapterPreExecutionResult` (`kind`: replace, allow, block, observe), with
strict decoders. It reuses `AdapterDescriptor`. The Claude PreToolUse
mapping is in the module doc.

`sdk_typescript.rs` exports by ts-rs to `packages/plugin-sdk/src/adapter-contract.ts`;
`sdk_contract_is_current_without_writing` fails on any drift. Regenerate:
`ARC_SDK_EXPORT=1 cargo test -p arc-ipc --lib plugins::sdk_typescript::regenerate -- --exact`.

**Where Rust and the SRS §5.4 sketch differ, the Rust structure wins.**
Rust uses snake_case, `adapter_id` and the typed descriptor.

`packages/plugin-sdk/package.json` is private, has no dependencies and sits
outside the root workspaces. bun.lock and root package.json are unchanged.

Community jobs keep `vendor`, `vendor_codex` and `vendor_ext` NULL.
**No migration**, and the schema pins are unchanged.

## Verified update (VND-016)

`arc-ipc/src/plugins/package_update.rs` has the following:

- The manifest `<dir>.arc-manifest.json`, written as `PackageManifest
  {format_version, vendor, files:[{path, sha256}]}`.
- The signature `<dir>.arc-manifest.json.sig`, written as
  `DetachedSignature {format_version, algorithm:"ed25519", key_id,
  signature}`, over the exact manifest bytes.
- `TrustedKeys {format_version, keys:[{key_id, algorithm, public_key}]}`.

Both files sit beside the package, never inside it.

`UpdateCheck` has six values: `file_tampered`, `checksum_mismatch`,
`signature_missing`, `signature_invalid`, `key_unknown` and
`path_escape`. `UpdateRefusal {vendor, scope, package_path, check,
subject}` is sent as `plugins.update.v1.refusal`.

The daemon side is `operations_capability::gate`, which routes to
`package_update_dispatch.rs`. That file is a stub and gives today's
unsupported reply. The pub(crate) `append_security_denied` writes the
`security.denied` row.

Refusal format: `UNTRUSTED_ADAPTER: the package update review failed ({check}).`
`<subject>.` `Installed version unchanged.` `Nothing was written.`

`plugins/package/signed.rs` holds the stub signatures: `UpdateRequest`,
`update`, `manifest`, `verify`, `manifest_path` and `signature_path`.

**Crypto.** `ed25519-dalek` 3.0.0 (dalek-cryptography, maintained, BSD-3)
is in `[workspace.dependencies]` and arc-cli with `default-features =
false` (no precomputed tables, no rand; `SigningKey::from_bytes` gives
fixed-seed test keys). It reuses the workspace `sha2 0.11.1`; the lock adds
curve25519-dalek, ed25519, signature, subtle and fiat-crypto, fetched.

## Test targets (one each, measured duration of the seam test)

- `arc-cli --test vendor_packages_a` (task-2):
  `packages_a_harness_drives_an_existing_installed_hook`, 0.37 s.
- `arc-cli --test vendor_packages_b` (task-3):
  `packages_b_harness_drives_an_existing_installed_hook`, 0.42 s. Also
  `vendor_lane_support/community.rs`, which is empty.
- `arc-cli --test plugin_update` (task-4):
  `plugin_update_seam_codex_package_through_the_registry_is_unchanged`, 0.03 s.

## Ownership (one writer per file per wave)

| Wave | Task | Files |
|---|---|---|
| 1 | task-1 | every file this seam created or changed, including `install_core*.rs`, `install_core/`, `registry.rs`, `package.rs`, `plugins.rs`, `hooks.rs`, `install_notice*.rs`, `trust_review.rs`, `operations_capability.rs`, `connection.rs`, `arc-ipc/src/plugins.rs`, Cargo.toml ×2, Cargo.lock, `vendor_lane_support/mod.rs`, closing.md, this file |
| 2 | task-2 | `plugins/package/{claude_code,qwen_code,antigravity}.rs` (+ their submodule dirs), `tests/vendor_packages_a.rs`, `tests/vendor_packages_a/`, `tests/codex_package.rs` (only the refusal test's vendor list, made list-independent) |
| 2 | task-3 | `plugins/package/{pi,opencode,deepseek_harness}.rs` (+ dirs), `plugins/envelope.rs` (+ dir), `arc-ipc/src/plugins/sdk.rs`, `arc-ipc/src/plugins/sdk_typescript.rs`, `packages/plugin-sdk/**`, `tests/vendor_packages_b.rs`, `tests/vendor_packages_b/`, `tests/vendor_lane_support/community.rs` |
| 2 | task-4 | `plugins/package/{codex_install,signed,codex}.rs` (+ dirs), `arc-ipc/src/plugins/package_update.rs`, `arc-daemon/src/package_update_dispatch.rs`, `tests/plugin_update.rs`, `tests/plugin_update/` |
| 2 | none | every other task-1 file is frozen |
| 3 | task-5 | every repository file, closing.md, traceability.md, frozen files and runner repairs, except qa.md |
| 3 | task-6 | `.arc-verify/phase-2-packages-sdk/qa.md` only, written once |

**Handoffs:** `sdk.rs`, `sdk_typescript.rs` and `adapter-contract.ts` go
to task-3. `signed.rs`, `package_update.rs` and
`package_update_dispatch.rs` go to task-4.

Lanes never edit Cargo.toml or Cargo.lock; a needed frozen file goes to
the Chief by exact path.

When the codex package's refusal test case for `claude` stops refusing
(Lane A), task-2 changes that case to a hook-only vendor.
