# phase-2-fallback-trust contract (wave 1 seam)

Tree a24aa7ff (HEAD c5522518). Wave 1 named these seams; wave 2 filled them.
Lane A: ADR-006, R-001; B: AT-PLG-02, ADR-013, R-002; C: R-016.

## Documentation gates (retrieved 2026-11-27)

- Cursor, https://cursor.com/docs/hooks: **PASS**. `beforeShellExecution`
  input `command`, `cwd`, `sandbox` (+ base fields); output `permission`
  allow|deny|ask, `user_message`, `agent_message`. Exit 0 uses the JSON;
  exit 2 = deny; other nonzero, crash or timeout fail open; invalid or
  schema-invalid JSON blocks; any deny wins. Ordering against `preToolUse`
  and `updated_input` visibility are **not documented**, hence D1.
- Codex, https://developers.openai.com/codex/plugins/build and
  https://developers.openai.com/plugins/deploy/submission: **PASS**. Pinned
  layout: portable Agent Plugins root `plugin.json` with
  `$schema: https://agent-plugins.org/schemas/1.0.0/plugin.schema.json`.
  Root keys: `$schema`, `name` (required), `version`, `description`,
  `author`, `homepage`, `repository`, `license`, `keywords`, `extensions`
  (`com.openai`: `interface`, `id`, `onboardingSkill`, `review`, `publication`;
  never `apps` or `hooks`). Codex discovers `hooks/hooks.json` by default;
  "Remove lifecycle hooks before public directory submission."

## Names and signatures

- Migration 0013 (expand-only, version 13): `adapter_installations(id PK,
  vendor, scope, settings_path, binary_path, binary_canonical_path?,
  binary_sha256?, outcome passed|refused, failed_check?, recorded_at_ms)`;
  passed needs path+digest; refused needs failed_check; index on (vendor,
  recorded_at_ms).
- `arc_ipc::client::identity`: `CAPABILITY = "client.identity.v1"`,
  `OPERATION_DECLARE = "client.identity.v1.declare"` with
  `DeclareRequest { role: ClientRole }`; `ClientRole` = `cli | gui |
  adapter{vendor} | hook_exec{vendor}` (serde tag `role`);
  `ERROR_UNTRUSTED_ADAPTER` ("UNTRUSTED_ADAPTER"),
  `ERROR_CLIENT_IDENTITY_ALREADY_DECLARED`, `AUDIT_SECURITY_DENIED`
  ("security.denied", existing audit class),
  `DESTRUCTIVE_OPERATIONS`, `is_destructive`, `set_process_role`,
  `process_role`, `on_connect(&UnixStream, Instant)` (shared connect path,
  after peer authentication).
- `arc_ipc::plugins::install_record`: `CAPABILITY = "plugins.install.v1"`,
  `OPERATION_RECORD = "plugins.install.v1.record"` with `InstallRecord`;
  `InstallScope`, `InstallOutcome`, `TrustCheck`, `TrustReview`,
  `TrustRefusal { check, path, observed, fix }`. Wave 2 advertises both.
- Daemon: `connection.rs` keeps `role: Option<ClientRole>` (None) per
  connection; `operations_capability::gate(..)` runs before any other
  dispatcher; `check(role, op) -> Verdict`.
  Writer: `policy_dispatch::Input::InstallRecord` -> `db_worker::policy`
  -> `install_record_dispatch::execute(conn, record, now_ms)`.
- CLI: `arcctl launch <VENDOR> -- <PROGRAM>...` -> `launcher::run`;
  `arcctl plugins package <vendor> --out <dir>` -> `plugins/package.rs::run`;
  `hooks install cursor --grade guard` ->
  `agent_hooks/cursor/guard_install.rs::configure`;
  `hooks run cursor --grade guard` routes `beforeShellExecution` to
  `agent_hooks/cursor/guard.rs::handle`.
  `cursor::GradeArg` routes; `--grade` for another vendor's install is
  refused. `install_notice::before_install(.., grade)` calls
  `trust_review::review(..) -> Result<TrustReview, TrustRefusal>`,
  `record::record(&InstallRecord)` (from `trust_review::install_record`)
  and, for the guard grade only,
  `install_notice/cursor_guard.rs::facts(executable) -> Option<GuardFacts>`.
  `main.rs` calls `client_role::declare(client_role::of(..))`:
  `hooks run <v>` -> adapter, `hook-exec --arc-vendor <v>` -> hook_exec,
  else cli (declares nothing).

## DESTRUCTIVE_OPERATIONS (R-016 item 3 scope)

| Operation | Source | SRS |
|---|---|---|
| `plugins.switch.v1.set` | crates/arc-ipc/src/plugins/switch.rs | L1744 |
| `policy.set_switch` | crates/arc-ipc/src/governor/wire.rs | L1740 |
| `daemon.pause` | crates/arc-ipc/src/governor/wire.rs | L1727 |
| `daemon.resume` | crates/arc-ipc/src/governor/wire.rs | L1727 |

No client-facing kill op: Reaper actions use the wrapper's private callback
socket (arc-ipc `reaper.rs`); `gc.*` does not exist. Every job, traffic,
`governor.launch`, `reaper.register.v1`, `adapter.observe.v1` and read op
of hooks and hook-exec stays allowed.

## R-016 item 1

Existing test: `arc-daemon --test managed_exec`
`current_user_ownership::built_cli_current_user_socket_and_job_ownership`.

## Chief decisions

- D1 Guard is an explicit fallback grade, `hooks install cursor --grade
  guard`: an ARC `beforeShellExecution` entry in place of the ARC
  `preToolUse` rewrite; the default Cursor install stays byte-identical.
- D2 Guard denies a governed local class (BUILD, TEST, LINT, TYPECHECK,
  DEV_SERVER, WATCH) only when the daemon is reachable and negotiates, the
  cursor switch is ON, the Governor is not paused and the cursor resolution
  is not Observe; otherwise it allows unchanged. It always allows managed
  `arcctl exec`, every hook-exec form `rewrite_literal` produces,
  UNKNOWN/OBSERVE and remote commands. The agent message names `<quoted
  absolute arcctl> exec -- <shell-quoted original argv>`.
- D3 `arcctl launch` accepts claude-code|claude, codex, cursor and refuses
  others with that list; reuses the managed-exec spawn, signal and exit
  path; registers a lifecycle-only job (never a Build permit) with vendor
  and session key; emits `adapter.observe.v1` session opened and closed.
  Daemon unreachable: spawn once, one stderr line. Claim: "process tree
  launched by ARC, vendor as declared by the user".
  Descriptor grades and the AT-PLG-04 precedence are unchanged.
- D4 The Codex package pins the layout above: no `hooks` key, `hooks/` or
  `hooks.json`.
- D5 Identity is declared, not OS-attested; undeclared and protocol-1 peers
  are trusted CLI. This does not defend against a same-user process that
  never declares a role.
- D6 Records go through `plugins.install.v1.record`; daemon unreachable ->
  install proceeds, notice says "review not recorded: daemon unreachable".
  A refused review records best-effort and writes zero bytes to settings
  and backups.
- D7 The review verifies the registered binary's canonical target but
  registers today's path; path checks canonicalize base and target (macOS
  /var -> /private/var).

## Wave 2 ownership (one owner per file)

- Lane A: arc-cli `agent_hooks/cursor.rs`, `agent_hooks/cursor/**`,
  `agent_hooks/install_notice/cursor_guard.rs`, `launcher.rs`,
  `launcher/**`, `plugins/health.rs`, `plugins/health/**`; any new daemon
  launcher module; arc-daemon `plugins/descriptors/adapters.rs`,
  `plugins/downgrade.rs`, `tests/plugins_descriptors*`; cursor test
  fixtures; regenerated desktop plugins wire/TS; `tests/guard_grade.rs`,
  `tests/managed_launcher.rs`.
- Lane B: arc-cli `plugins/package.rs`, `plugins/package/**`,
  `tests/codex_package.rs`, `tests/fixtures/codex_package/**`.
- Lane C: arc-ipc `client/identity.rs`, `plugins/install_record.rs`;
  arc-daemon `operations_capability.rs`, `install_record_dispatch.rs`,
  `capability_advertisement.rs`; the arc-storage writer and its `lib.rs`
  line; arc-cli `client_role.rs`, `agent_hooks/trust_review.rs`,
  `agent_hooks/install_notice.rs`, `agent_hooks/install_notice/**` (except
  cursor_guard.rs), `agent_hooks/claude/**`, `agent_hooks/codex/**`,
  `tests/binary.rs`, `tests/binary/install_consent*`,
  `tests/binary/hooks_install.rs`, `tests/binary/install_transaction.rs`,
  `tests/plugin_trust.rs`.
- No lane edits `main.rs`, `hooks.rs`, `plugins.rs`, the migration, arc-ipc
  `client.rs`, arc-daemon `connection.rs`, `policy_dispatch.rs` or
  `db_worker/policy.rs`.
- Recorded at integration: Lane A also changed arc-storage `attribution.rs`
  (+ `roots_tests.rs`, the launch Proven root), the `exec.rs`
  `launcher_route` line and daemon `db_worker/attribution.rs` docs; the
  task-2 review accepted them.
