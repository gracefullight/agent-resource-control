# Phase 2 vendor catalogue and long leases — independent QA

Snapshot reviewed: commit `1e03914e` (tree `81798ec5`): contract wave
(tree `2ede7ef0`) plus Lanes A, B (with its `cases.rs` repair) and C, over
baseline `9db0f7c7` (tree `562e55b5`). Read-only review against contract.md, closing.md and SRS L456, L459,
L461, L991 with L649-650, L3076-3083, L3387. I ran no cargo or bun target;
execution evidence is the runner's passing check. traceability.md is
unchanged here, so the six rows are still Pending.

## Blocking defects

1. `apps/desktop/src-tauri/tests/registered_commands_support/plugins.rs:7`.
   Blocks VND-001 item 29 (desktop half). DEC-003 parity through the
   registered bridge has no passing test. The only test checks that an
   unadvertised peer is refused. `plugins_cli` sends the bridge's request
   over a raw socket and never goes through `plugins_list` or
   `bridge/plugins.rs`. Owner: task-integration, because the file is
   outside every wave-2 lane. Fix: invoke `plugins_list` through `App`
   against a fixture daemon and compare it with `--json` minus project scope.
2. FIXTURES rule (no reads of real vendor installations). Blocks VND-004
   items 1-4, 6, 7 and AT-PLG-04 items 1-4, 6. `detection::detect`
   (`crates/arc-daemon/src/plugins/detection/mod.rs:42-45`) resolves
   documented global files under `/` whenever `ARC_PLUGINS_SYSTEM_ROOT` is
   unset. These daemons never set it, so they read the host's
   `/etc/codex/*`, `/etc/grok/*` and
   `/Library/Application Support/{ClaudeCode,Cursor,QwenCode,opencode}/*`:
   - `crates/arc-cli/tests/plugins_cli/cases.rs:28-50`, `start()`, used by
     the AT-PLG-04 and DEC-003 tests (owner Lane B);
   - `crates/arc-cli/tests/fixtures/plugins_daemon.rs:45-83`, contract
     fixture (owner task-integration in wave 3);
   - `crates/arc-daemon/tests/plugins_descriptors.rs:24,52` (owner Lane B);
   - `crates/arc-daemon/tests/plugins_detection.rs:49`, the seam test
     (owner Lane A);
   - `crates/arc-daemon/src/plugins/mod.rs:83-90`, the unit test through
     `detect` (owner task-integration).

   The outcome depends on the host: with Claude Code managed settings
   present, Claude no longer matches the `not_discovered` golden asserted by
   `served_descriptors_and_resolutions_are_the_rust_catalogue` and
   `cli_json_is_the_rust_catalogue_and_matches_the_desktop_request_form`. Fix: set an empty fixture `ARC_PLUGINS_SYSTEM_ROOT`, as
   `plugins_detection/fixture.rs:85` does, or move it into `Context`. The `plugins_cli` PATH also
   ends in host `/usr/bin:/bin`.

## Production-path requirements

- Offline, bounded detection holds. `version.rs`: cleared environment
  (PATH and HOME), null stdin, own process group, 2 s deadline, group kill,
  reaped through `child_wait`. `locate.rs` reads only regular files of at most 1 MiB
  with `O_NONBLOCK`, and caps PATH, directory and glob entries. Nothing
  writes. Tests: items 25 (query and descendant stopped) and 28 (roots
  unchanged byte for byte; exact recorded argv).
- DEC-003: the CLI equals the daemon record (`full.rs` item 29). The CLI and
  the bridge request form agree outside project scope (`plugins_cli`). The
  registered bridge itself is untested (B1).
- Downgrade: `downgrade::resolve` follows the contract precedence. Managed
  has no code path. The AT-PLG-04 CLI test asserts `mode`/`mode_reason`
  over real Lane A detection, not only labels. The desktop view renders the
  Rust-generated goldens. Rewrite appears only for the exact recorded
  versions 2.1.327 and 2026.11.13 (follow-up F1).
- Marketplace Link is `None` for every vendor; the decoder rejects non-https.
- Unobserved fields render `Unavailable · not observed by ARC` (Rust, CLI, Bun).
- TRF-019: The DEV_SERVER lease is visible while BUILD is granted:
  `dev_server.rs:105-148` checks that the DEV_SERVER permit is ACTIVE in
  SQLite and in `arcctl job diagnostics` when the BUILD permit becomes
  ACTIVE under window 1, on both the exec and the hook routes.
- Burst QUEUED reason: `watch.rs` shows QUEUED with no permit and no start,
  the `start_rate` key in SQLite, `wait start_rate` in JSON and text
  diagnostics, then a grant at or after the token time and one start. A
  cancelled start has zero starts and no permit.
- Projections: `projection.rs` and the seam test show
  UNKNOWN/UNKNOWN/UNRESOLVED_COMMAND/OBSERVE with null admission, never BUILD
  or DEV_SERVER, for the native, catalogue, Python and v1 readers and the
  protocol-1 snapshot. Only `traffic.long-lease.v1.diagnostics.job` returns
  the exact record.
- Release exactly once: permits end RELEASED with one row per job. A double
  release is not detectable (C5).
- FIXTURES otherwise hold (cleared env plus `instrumentation::forward`,
  kill-on-drop, observed-state waits, 60 s watchdog); exceptions B2, F3.
- Limits: `types.rs` is 441 lines (cap 443) and arc-ipc `traffic.rs` is 483
  (cap 483). The largest changed source file is `exec/traffic.rs` at
  exactly 500. `dashboard.test.ts` is 766 lines, 764 of them pre-existing.
  There are 57 Bun test files before and after, so no new file was added.

## Cannot-fail or weak assertions

- C1 `plugins_detection.rs:65-68`: `vendors.len() == 11` follows
  automatically once `decode_report` has accepted the record.
- C2 `downgrade.rs` `managed_is_never_produced…`: `assert_ne!(mode,
  Managed)` has no reachable failing path; it only guards against a
  future regression.
- C3 `plugins-cases.ts:207,241`: `record.mode === "rewrite"` and
  `marketplace_link === null` check the fixture input, not the rendered view.
- C4 `plugins-cases.ts:115` and `plugins_cli/cases.rs:145-150`: the "no
  rewrite or managed" text check passes partly because the capability
  label is "Command replacement". The real check is the `Coverage: Observe ·`
  line.
- C5 `long_lease/common.rs:160-172` `assert_released_once`: it checks only
  the final row state, so a second release of the same permit cannot fail it.
- C6 `plugins_cli.rs:123`: `adapter_reasons.len() == 3` fails only if
  `VendorId::ALL` changes. C7 `dev_server.rs:129`: grant ≥ lease time holds
  by spawn order.

## Follow-ups (not blocking)

- F1 `downgrade.rs:166-170`: Rewrite is shown for an in-range Claude Code or
  Cursor even though ARC's hook installation is never observed (Enabled is
  unavailable). The Chief should decide whether Coverage should require an
  observed installed hook. `2.1.327-beta` parses as in range.
- F2 `scripts_python/tests.rs`: Lane C removed `vite`, `vite dev`,
  `webpack serve`, `webpack --watch` and `webpack -w` from the UNKNOWN
  expectations. This is the replaced-expectation exception; the Chief
  should confirm it.
- F3 `long_lease/watch.rs:13-64`: the second WATCH start has to queue within
  the 3 s token interval, which depends on host speed.
- F4 `detection/mod.rs`: `ARC_PLUGINS_SYSTEM_ROOT` is an undeclared daemon
  environment input. It contradicts the `Context` doc comment
  (`plugins/mod.rs:22-23`) and contract.md.
- F5 Worst case, about 10 hung queries × 2 s reaches the 20 s `DEADLINE`, and
  the whole catalogue becomes `PLUGINS_UNAVAILABLE`.
- F6 `version.rs:62-64`: group killed after reaping (PID-reuse window).
- F7 `locate.rs:193-200`: `npm_version` probes 8 ancestors, possibly above
  the fixture root.
- F8 `plugins_single_daemon/composition.rs:116`: the fixture supplies
  `ARC_SOCKET_PATH`, so reaching one daemon proves the installed commands
  name no other socket, not how the default socket is resolved. The Codex
  event (line 71) is hand-written, not recorded.
- F9 Lane C changed `arc-cli` `hooks.rs`, `job/diagnostics.rs` (with their
  `long_lease` submodules) and `arc-detector` `lib.rs`,
  `scripts/{commands,resolver}.rs`. None of these is in the ownership table.
  `admission.rs` is at 497 lines.
- F10 closing.md does not yet name the lane tests; R-006 tests not
  cross-checked here. task-integration adds names and sets the rows.

Skills: oma-qa. Checks: git provenance, file reads, line counts.
