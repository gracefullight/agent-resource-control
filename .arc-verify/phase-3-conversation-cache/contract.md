# Phase 3 conversation and cache: wave-1 seam contract

Base: HEAD e252b1bd, tree 0afbce83. This is a seam only: no lane behaviour and no test of a stub value. Cargo.toml and Cargo.lock are unchanged.

## Kinds and switches
- `SweepKind` gains `Conversation` and `Cache`. `ALL` has 7 kinds; `OWNED`/`is_owned()` has 5, so both use the owned gate, the fixed scope (`conversation`, `cache`) and the birth route (`arc-ipc/src/sweep.rs`). The CLI `Kind` accepts both; scan, inventory, run, history and metrics list them. Desktop: the TS union, `SWEEP_KINDS` and `SWEEP_SWITCH_KEYS`, pinned in `contracts.test.ts`.
- Legacy projection: none on the wire, because all three components ship in one release. In storage, each kind maps to one column: `project`/`docker` to `ledger_kind`, owned-resources kinds to `ledger_kind_ext`, and the new kinds to `ledger_kind_gc`.
- `sweeper.conversations` ON, `sweeper.cache` ON, `sweeper.shared_cache` OFF and `sweeper.disk_pressure` ON (SRS 15.5; `GovernorSwitchKey::SWEEP` has 15 keys). Each change writes one `policy.changed` row.
- `owned::gate(c, kind)` covers both kinds: Governor or `sweeper.enabled` OFF gives Closed, and the kind switch OFF or scan-only gives RecordOnly (`sweeper.conversations off`, `sweeper.cache off`). Start barriers `start_guard::Point::{ConversationDelete, CacheDelete}` are `conversation-delete` and `cache-delete`.

## Migration 0017
Expand-only `0017_conversation_cache.sql`:
- `gc_operations.ledger_kind_gc` CHECK IN ('conversation','cache') AND the other two kind columns NULL; unique partial `idx_gc_ledger_gc_resource(resource_id)`; `idx_gc_ledger_all_kind_state` on the three-way COALESCE.
- `resource_births_gc`: the `resource_births` columns, with `sweep_kind` IN ('conversation','cache').
- `conversation_records(resource_id PK, session_key 64-hex, record_fingerprint, size_bytes, last_activity_at, vendor_format_version)`: no text and no path.
- `artifact_records(resource_id PK, created_by, size_bytes, reproducible, protection_state UNPROTECTED|PROTECTED|SHARED, file_identity, catalogue_class, use_count, rebuild_cost, newest_mtime_at, observed_at)`.

Ledger-kind reads go only through `arc_storage::gc_ledger::kind` (`ledger_kind!()`/`ledger_kind!("g")`, `column`, `columns`). gc_ledger.rs, recovery.rs, transitions.rs and the worktree, browser and process stores now use it. `births::record` writes `births::table(kind)`; `for_resource` reads both tables.

Every 16→17 pin is updated (arc-storage, arc-daemon, `sweep_contract` doctor "Version 17", the `schema_step_back` UNDO 17 and the retention test's undo).

## Frozen interfaces
- **(a) Record path.** `BirthEvent.record_path: Option<&Path>` and `BirthReport.record_path: Option<String>`, which is valid only for `conversation` and must be absolute. It carries the record's `/.vol/<device>/<inode>` identity path, never the transcript path or file name. Route: hook payload `transcript_path` → `hooks/record_path.rs::observed(vendor, event)` → `usage_fields::annotate` writes `--arc-record '<path>'` after `--arc-session` → `main.rs` HookExec `--arc-record` → `exec::run_hook` → `exec/births/record.rs::{parse, with_record, scoped}` → `births.rs` fills event and report. run.rs is unchanged. A scoped record path alone makes a run observed. `Recognizer::interested_in(event)` defaults to `interested(argv)`. That identity path is stored only as the claim's `resource_objects.canonical_path`.
- **(b) Inert dispatched stubs.** `arc-daemon/src/sweep/{conversation,cache}.rs` (`scan`, `run_now`, `cadence`, `has_scope`; `conversation::removed`) and `arc-cli/src/exec/births/{conversation,cache}.rs`, both registered among the 5 `RECOGNIZERS`.
- **(c) Safety validator.** `sweep/safety.rs::validate(&Subject{kind, row, path, read_identity}) -> Outcome::{Proceed, Protected(&str), Failed(&str)}`. Wave 1 checks the recorded identity, the current identity and `ProcessActivity` (cwd or open file). An io error maps to `VALIDATOR_UNREADABLE` (PermissionDenied), `VALIDATOR_TOOL_TIMEOUT` (TimedOut) or `VALIDATOR_TOOL_CRASHED`; no recorded identity gives `VALIDATOR_IDENTITY_MISSING` (`owned::VALIDATOR_ERRORS`).
- **(d) Recording point.** `gc_ledger/outcomes.rs`: `skipped_protected(c,id,reason,now)`, `revalidation(c,id,attempt,now)`, `reclaimed(c,id,Measured{before_allocated,after_allocated},now)`, `failed(c,id,code,partial,now)`, `skipped_protected_count`, `reclaimed_allocated_bytes`. They delegate to `protect`/`fail`/`revalidated`/`verified`. Audit class `gc.candidate.revalidated` (`AUDIT_REVALIDATED`) is reserved for one row per attempt.
- **(e) Lane B sources.** `sweep::project::{catalogue, priority}` are now `pub(crate)` (`priority::Background::enter`), plus `project::walks_started()`, `project::{inactivity, remove}` (`remove::Prepared::capture`, `remove::remove(Prepared) -> Removal`) and `arc_platform::NativeFilesystem::free_bytes`.
- **(f) Foreground wait.** `arc_storage::traffic_waiting::foreground_queued(c) -> bool`: a `traffic_entries` row is `QUEUED`.
- **(g) Internal limits.** `sweep/internal_limits.rs::current() -> Limits{conversation_ttl_ms 14 d, cache_inactivity_ms 30 d, disk_pressure_free_bytes 10 GiB, pass_io_budget_entries 200000, tool_timeout_ms 30000}`. The test seam is `ARC_SWEEP_LIMITS_FILE`, an absolute path to a JSON subset; unset in production. It is never a UI or CLI input. Lane B adds the test-only trace seam `ARC_SWEEP_CACHE_TRACE_FILE` (`sweep/cache/trace.rs`), with the same rules.

## Names
- Metrics: `gc.conversation.removed`, `gc.skipped.protected`, `gc.reclaimed.allocated_bytes`. They are additive and zero-omitted on the wire and in text. In wave 1 their reads are 0.
- New reasons: 'sweeper.conversations off', 'sweeper.cache off', 'sweeper.shared_cache off', 'unsupported format', 'not a standalone file', 'live build', 'not rebuildable'; `owned::REASONS` has 21.
- Run verbs: deleted (conversation), removed (cache). Desktop first-run lists chat histories and rebuildable caches with no number and no Undo wording.

## Tests
`sweep_conversations.rs`, `sweep_caches.rs` and `sweep_safety.rs` hold one seam test each: the switch round trip with one `policy.changed` row per change (helpers in `fixtures/sweep_daemon.rs`), and scan-only record-only runs of every owned kind.

## Lane A
Wave 2: `arc-daemon/src/sweep/conversation.rs`, `sweep/conversation/*`; `arc-cli/src/exec/births/conversation.rs`; `arc-cli/src/hooks/record_path.rs`; `arc-cli/src/agent_hooks/**`; `arc-daemon/src/sweep/telemetry.rs`, `sweep/telemetry/*`; `arc-storage/src/conversation_records.rs`; `arc-cli/tests/sweep_conversations.rs`, `sweep_conversations/*`.

## Lane B
Wave 2: `arc-daemon/src/sweep/cache.rs`, `sweep/cache/*`; `arc-cli/src/exec/births/cache.rs`; `arc-storage/src/artifact_records.rs`; `arc-cli/tests/sweep_caches.rs`, `sweep_caches/*`.

## Lane C
Wave 2: `arc-daemon/src/sweep/safety.rs`, `sweep/safety/*`; `arc-storage/src/gc_ledger/{transitions,outcomes}.rs`; `arc-daemon/src/sweep/{worktree,browser,process,project,docker}.rs` and their `/*`; `arc-daemon/src/sweep/metrics.rs`; `arc-cli/src/sweep/{history,metrics}.rs`; `arc-cli/tests/sweep_safety.rs`, `sweep_safety/*`. Signatures (c) and (d) stay frozen.

Every other file has no wave-2 writer, including `arc-ipc/**`, `gc_ledger.rs`, `gc_ledger/{kind,recovery}.rs`, `births.rs`, `traffic_waiting.rs`, migration 0017, `sweep/{mod,scan,owned,births,start_guard,internal_limits}.rs`, `exec/births.rs`, `exec/births/record.rs`, `hooks/usage_fields.rs`, `fixtures/sweep_daemon.rs` and the desktop.

## Integration
Wave 3: wiring and repairs in any file. It alone writes `docs/requirements/closing.md` and `traceability.md`. QA alone writes `qa.md`.
