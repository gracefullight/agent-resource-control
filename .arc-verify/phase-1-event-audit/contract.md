# Phase 1 event-audit contract

Baseline tree `93230a63f4e900d42e23b941da2ff9af4830ac77`. Skills: oma-backend, oma-db, oma-debug. Reuse SQLite WAL, `audit_events` and the writer; no migration or dependency.

## Interface and lane boundaries

`arc_storage::audit::{Class, Severity, Event, append}` provides class, severity, optional redacted entity/JSON and millisecond timestamp. `append(&Connection, &Event)` inserts a random-ID row without updates, deletes or an explicit commit. It joins an existing transaction; otherwise SQLite autocommits the statement. It rejects timestamps above `MAX_TIMESTAMP`, empty/control-character/over-256-byte entities and JSON over 8192 bytes. Exclude raw requests, commands, paths, environments, credentials and vendor session IDs. Clients cannot submit `Event`s.

`db_worker::audit::append(&DbClient, Event, deadline)` sends `jobs::Operation::Audit` to the bounded writer, unpacks `jobs::Value::Audit`, and returns `Result<(), &'static str>`; `connection::audit_handler::Handler` exposes the callback. Append state changes in their existing transaction so writes commit or roll back together. Preserve fail-open, ownership checks and retry idempotence. Keep legacy `POLICY_SWITCH_CHANGED`, `POLICY_CONFIGURATION_CHANGED` and `reaper.decision` rows/readers and SRS §14.5 retention, including 180-day redacted GC audits.

`arc_ipc::audit::OPERATION_ADAPTER_OBSERVATION` is `adapter.observe.v1`. `AdapterObservation` permits `Detected { vendor }`, `Unhealthy { vendor, reason }`, or `Session { vendor, event, session_key }`. Events: `opened`/`closed`; reasons: `missing_session_identity`, `invalid_session_event`, `session_digest_unavailable`. `SessionKey` is the validated 64-hex vendor/session digest calculated by the hook. `decode` bounds payloads and rejects unknown fields. Lifecycle implements protocol-checked dispatch and fail-open for unavailable, older or rejecting daemons.

`audit_lifecycle::dispatch`, `audit_job::{classified, denied}` and `resource_audit::start` are no-ops. The classification hook receives a static operation and validated `arc_ipc::Classification` (finite class, locality, reason and uncertainty enums), only for successful responses to the three classification operations. No raw payload reaches job hooks; log actual denied validated requests with bounded operation/caller data. The supervisor supplies the writer and aborts/joins pressure observation before shutdown.

| Lane | Classes (6 / 6 / 7) |
| --- | --- |
| Lifecycle | `daemon.started`, `daemon.stopped`, `adapter.detected`, `adapter.unhealthy`, `session.opened`, `session.closed` |
| Job/security | `job.classified`, `job.queued`, `job.admitted`, `job.completed`, `job.failed`, `security.denied` |
| Resource | `resource.pressure`, `policy.changed`, `gc.candidate.found`, `gc.candidate.protected`, `gc.delete.started`, `gc.delete.completed`, `gc.delete.failed` |

## Exclusive files and handoffs

Prefixes: `D` = `crates/arc-daemon/`, `C` = `crates/arc-cli/`, `S` = `crates/arc-storage/`, `I` = `crates/arc-ipc/`. `D/{a,b}` expands each path; `/` includes descendants. Only the named lane edits its paths; helpers go in its test directory. Fixtures are read-only; report other needs to the Chief.

- Lifecycle: `D/{src/lifecycle.rs,src/connection/audit_lifecycle.rs,tests/phase1_event_audit/lifecycle.rs,tests/phase1_event_audit/lifecycle/}`; `C/{src/hooks.rs,src/hooks/session_key.rs,src/agent_hooks/claude.rs,src/agent_hooks/claude/}`. Handoff: `lifecycle.rs`; retain pressure start/abort/join and writer callback.
- Job/security: `D/{src/db_worker/jobs.rs,src/db_worker/traffic.rs,src/connection/audit_job.rs,src/connection/reaper_dispatch.rs,tests/phase1_event_audit/job_security.rs,tests/phase1_event_audit/job_security/}`; `S/{src/jobs/transitions.rs,src/jobs/traffic/admission.rs,src/jobs/traffic/lifecycle.rs,src/jobs/traffic/pressure.rs}`. Handoff: `jobs.rs`; retain `Audit`. Observer relay is a possible denial trigger, not a tested case.
- Resource: `D/{src/resource_audit.rs,src/reaper.rs,src/reaper/,tests/phase1_event_audit/resource.rs,tests/phase1_event_audit/resource/}`; `S/{src/policy/change_audit.rs,src/reaper.rs,src/reaper/}`. Handoff includes `resource_audit.rs`. Keep process ownership/fencing and legacy decisions. Completion requires an observed wrapper-confirmed process outcome; do not claim file deletion or invent reclaimed bytes. Controlled Meter pressure is not an OS-raised event and cannot close POL-003/MET-007.
- Frozen shared files: `S/{src/lib.rs,src/audit.rs}`; `I/{src/lib.rs,src/audit.rs}`; `D/{src/db_worker.rs,src/db_worker/audit.rs,src/connection.rs,src/connection/audit_handler.rs,src/connection/classification.rs,src/connection/classification_audit_tests.rs,src/policy_connection.rs,tests/traffic_policy.rs,tests/transport_unit.rs}`; all manifests and lockfiles. No lane writer. Existing binaries register lane tests.
- Integration owns `docs/requirements/{closing.md,traceability.md}`. QA alone writes `.arc-verify/phase-1-event-audit/qa.md` for its reviewed snapshot. This task owns this contract.

Event tests use isolated offline product routes, never direct expected-row insertion; check coupled transactions and old rows after activity and restart. Preserve unrelated Claude settings and repeatable install/uninstall. Built children need cleared environments, temporary HOME, explicit config and forwarded `LLVM_PROFILE_FILE`; use `tests/support/instrumentation.rs` for exact comparisons. Wait for observed states, guard children on every exit, use at least 60-second watchdogs and separate EOF pipes. Reuse provisioned fixtures; no nested builds.

## Actual seam checks

`cargo test --offline -p arc-daemon --test transport_unit` passed 50/50 (0.08 s), including seams:

- `audit_lifecycle::seam_lifecycle_hello_over_connection`
- `audit_job_security::seam_job_classification_over_connection`

The `classification_observer_never_passes_workspace_cache_responses` and `classification_observer_passes_only_successful_typed_results` tests also passed. They exercise the shared callback guard, not audit event generation.

`cargo test --offline -p arc-daemon --test traffic_policy audit_resource` passed `audit_resource::seam_resource_legacy_policy_audit_joins_the_caller_transaction` (1/1, 0.01 s). IPC session-observation test passed 1/1 (0.03 s; existing `ts-rs` warnings). Scoped daemon formatting and all-target Clippy passed. No new test binary was added.

Earlier real-daemon seams hit fixture-lock EPERM; a later runner integration check passed. This actor still gets EPERM opening `/var/folders/r9/0qvpcx794n385zwgzwfvt55h0000gn/T/arc-fixtures-501.lock`; `arcctl`, `arc-exec-fixture` and `arc-daemon` exist. No real-daemon events are established here. ADR-003 remains Partial, item 2; Phase 1 is 66 Complete, 3 Partial, 0 Pending, 2 Blocked.

## Runner verification contract

The runner owns these four commands, coverage, traceability, architecture and the prewarmed workspace-duration gates:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
bun test apps/desktop/tests/bridge-client.test.ts apps/desktop/tests/contracts.test.ts apps/desktop/tests/credits.test.ts apps/desktop/tests/dashboard.test.ts apps/desktop/tests/governor-contract.test.ts apps/desktop/tests/governor.test.ts apps/desktop/tests/lifecycle.test.ts apps/desktop/tests/meter.test.ts apps/desktop/tests/traffic-scripts-contract.test.ts apps/desktop/tests/traffic-scripts.test.ts scripts/coverage/accounting.test.ts scripts/coverage/desktop-foundation.test.ts scripts/coverage/evidence.test.ts scripts/coverage/gate.test.ts scripts/coverage/hygiene.test.ts scripts/coverage/terminal-outcomes.test.ts scripts/coverage/traffic-accounting.test.ts scripts/harness/coverage-reuse.test.ts scripts/harness/equivalence.test.ts scripts/harness/traffic-targets.test.ts scripts/requirements/traceability-parser.test.ts scripts/requirements/traceability.test.ts
```
