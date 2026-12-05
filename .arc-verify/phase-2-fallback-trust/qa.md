# phase-2-fallback-trust QA (task-6, read-only)

Snapshot: commit f5b5a708, tree fcb688d2 (task-2 attempt 3, task-3, task-4
over baseline c5522518 / tree a24aa7ff). Execution evidence: runner log `integration-checks/2026-11-27T03-03-07-417Z.log`
(plugin_trust 13/13 in 1.38 s, binary install_* passed) and `01-56-19-207Z`
(plugin_trust 13/13 in 1.68 s, codex_package 6/6 in 0.06 s). In 03-03:
guard_grade 7/7 in 1.38 s, managed_launcher 5/5 in 2.52 s, codex_package 6/6,
plugins_cli 9/9. Every new binary is under 15 s. QA ran no cargo test itself.

Verdict: **no BLOCKING finding.** Every open HOST item maps to a named
passing production-path test; gaps are stated below.

## Item map

| Row / item | Named tests | Path |
|---|---|---|
| ADR-006 2, R-001 2 (Guard) | `guard_grade` `adr_006_guard_denies_a_governed_build_*`, `adr_006_guard_redirect_waits_on_a_held_build_permit_*`, `adr_006_guard_allows_every_d2_case_*`, `install::adr_006_guard_{install_replaces_*,default_cursor_install_is_byte_identical_*,health_probes_*}` | installed hooks.json command via `/bin/sh`, built arcctl, real daemon |
| ADR-006 3, R-001 3 (Launcher) | `managed_launcher` `r_001_launcher_{runs_the_agent_once_*,forwards_a_signal_*,spawns_once_when_the_daemon_is_unreachable,refuses_an_unknown_vendor_*}`; arc-storage `roots_tests::only_a_declared_launch_registration_is_a_lifecycle_root` | built arcctl, real daemon, meter JSON and SQLite |
| AT-PLG-02 1, ADR-013 1 (codex), R-002 1 | `codex_package` `at_plg_02_codex_package_holds_only_documented_keys_*`, `at_plg_02_validator_rejects_*` (negative), `at_plg_02_*_byte_identical` | built arcctl, no daemon needed |
| AT-PLG-02 2, R-002 1, ADR-013 2 | `codex_package` `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one`; `binary` `install_consent::vnd_008_{notice_precedes_the_first_write_*,dry_run_prints_the_notice_*}` | built arcctl |
| R-016 1 | `managed_exec` `current_user_ownership::built_cli_current_user_socket_and_job_ownership` (ok in all 5 logs) | built CLI, real daemon |
| R-016 2 | `plugin_trust` `review::r_016_trust_review_{group,world}_writable_binary_is_refused`, `..._settings_symlink_escape_is_refused`, `..._passed_prints_the_digest_*`, `..._unreachable_daemon_*` | built arcctl, real daemon, adapter_installations |
| R-016 3 | `plugin_trust` `operations::r_016_operations_{plugin_switch_set,policy_set_switch,daemon_pause,daemon_resume}_is_refused_to_narrowed_roles`, `operations::r_016_operations_identity_is_declared_once_*`, `identity_bytes::r_016_operations_built_hook{,_exec}_declares_*`, `seam_undeclared_cli_*` | see gap G1 |

The EXTERNAL items (AT-PLG-02 3, R-002 2) are not reviewed.

## Checks

- Guard against the cited Cursor docs (contract gate): deny is exit 0 with
  `permission`, `user_message` and `agent_message`; allow is
  `{"permission":"allow"}`. Vendor OFF exits 1 with no output, which the
  docs treat as fail-open ("other nonzero fails open"), not as a JSON allow.
  The deny names `'<abs arcctl>' exec -- <argv>`, and running that command
  passes the Guard. Paused, Observe, OFF, unreachable and the disable
  variable each allow; the deny is re-checked after paused, Observe, OFF.
- Launcher: the argv (including `""`, `|` and `two words`), cwd, env
  (instrumentation-normalised) and stdin/stdout match a direct baseline.
  Exit 3 and SIGTERM are preserved. The job is UNKNOWN with no permit, the
  inner `arcctl exec` build is admitted, `session.opened` then
  `session.closed` are recorded under the job's key, and Proven cursor CPU
  appears in the meter JSON and the interval store.
- Trust review zero bytes: refusals snapshot all of HOME plus the symlink
  target, for each of the three vendors, and the dry run is byte-identical.
- Journal repair: `binary` `install_transaction::journal_restores_*_when_cleanup_fails_after_publish`
  (Claude and Codex, fresh and update), in-process with a cfg(test)
  post-publish fault that cannot be injected into the built binary.
- Destructive list: arc-ipc's operation constants have no gc, kill or
  job.cancel op; the four contract ops are complete.
- 500 lines: every changed `.rs` file is ≤ 500. The largest are arc-ipc
  `client.rs` (499) and `downgrade.rs` (485). The JSON fixtures were already
  over before this wave.
- AT-PLG-04: `plugins_cli.rs` has no diff from c5522518; the test ok. The
  `downgrade.rs` diff is doc-only. `exec/run.rs` and `vendor_gate.rs` have
  no diff.
- Fixtures: cleared env, temp HOME, explicit PATH/socket; waits on
  observed state with a 60 s watchdog (fixture `sleep` loops poll files);
  kill-on-drop; dirs removed; no real vendor or account reads.

## Assertions that cannot fail (harmless: the preceding check carries them)

- `managed_launcher.rs:161` `cpu > 0.0` and `:167` `proven > 0.0`:
  `vendor_cpu` and `proven_cpu` already filter `> 0`.
- `codex_package.rs` ROOT_KEYS loop after `validate(&out)`: same constant.
- validator negative case `!error.is_empty()` after `expect_err`. It also
  does not assert which rule rejected the input.
- Guard `stub.count()==0`: only guards against the hook running the
  command itself (Cursor runs it).

## Production-path gaps and follow-ups (none block an item)

- G1 (task-4): the R-016 3 refusals use a raw same-user peer that declares
  the role. The built-binary declaration is shown against a fake
  advertising daemon (`identity_bytes`). No built binary sends a destructive
  operation under a narrowed role, so the proof is composed: real daemon
  gate plus pinned frames. Guard denials do show the built hook's narrowed
  connection still reading from the real daemon. The R-016 evidence must
  state D5 plainly:
  - the identity is declared, not OS-attested;
  - a never-declaring peer, an unparsable `--arc-vendor` and a hook-exec'd
    child `arcctl` are all trusted CLI.
- G2 (task-4): the owner (binary and settings), regular-file and
  canonical-path refusals have no production-path test. The binary owner
  check has only the unit predicate test; the settings-owner walk has none.
  Every refusal test uses `--scope user`, so workspace scope is untested.
- G3 (task-2): the Guard denies only BUILD and TEST through the production
  path. The LINT, TYPECHECK, DEV_SERVER and WATCH mappings are untested.
- G4 (task-2): `literal_argv` allows compound, quoted, assignment-prefixed
  and redirected commands without asking the daemon. That is fail-open
  beyond D2's listed allow cases. An advertised daemon that rejects or
  times out is untested; the "non-negotiating peer" case has no
  advertisement, which is the same path as unreachable.
- G5 (task-2): ownership. Lane A changed arc-storage `attribution.rs` and
  `roots_tests.rs`, arc-cli `exec.rs` (4 lines) and the daemon
  `db_worker/attribution.rs` doc. None is on Lane A's contract list and no
  other lane touched them; Chief ratification is needed. The Proven root
  also matches any direct `arcctl exec --arc-vendor X --arc-session Y`
  ("vendor as declared by the user"). Inner builds group under their own
  root.
- G6 (task-2): with Guard installed, `plugins list` still shows Cursor
  Rewrite (descriptor mode, not installed grade); the unreachable launch
  test does not assert the one outage line.
- G7 (task-3): validator `OPENAI_KEYS` includes `id`, which contract D4
  does not list. `r_002_adr_013` installs by copying into
  `~/.codex/plugins/arc`, so "package alone writes no hooks" rests on the
  package content, not on a Codex loader (no live vendor).
- G8 (task-4): `adapter_installations` lacks the surface, version, source
  and rollback-point fields of SRS L1996. The `/tmp` fixture of the
  unreachable-daemon test is removed only on success.
- Runner flakes outside every lane file (flake rule; watch next check):
  `traffic_native_tools` `go_offline_*` failed once (01-56), passed on
  retry and in all other logs; `managed_exec` `phase1_savings::...::
  observer_group_stop_and_continue_*` failed once (03-03), passed in the
  four earlier logs.
