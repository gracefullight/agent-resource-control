# Phase 1 event-audit QA (oma-qa)

## Reviewed snapshot

Commit `d3c943242b99f6a21b9147d60ffd82bcf6b28224`, tree `c651d67018fc8a77d38a35034e74a3a41027668a` (equal to `HEAD^{tree}` here). It descends from baseline `bdb06de8` (tree `93230a63`) and contains all three lane deliveries. The diff against the baseline is 55 files, +4435/−457. Every changed `.rs` file is at most 498 lines. `docs/requirements/{closing.md,traceability.md}` are **unchanged** in this snapshot, so ADR-003 is still Partial (item 2) and Phase 1 is still 66/3/0/2 here. Later integration edits are out of scope. `av.yaml` could not be read (`Operation not permitted`) and Serena was unavailable, so the review read files directly.

## Method

I read the contract, each lane's product diff and each named test. I ran no build, Clippy or tests, because the user's standing instruction says not to run tests. Results below come from runner logs under the mission's `.agent-valley/integration-checks/`. The main log is `2026-11-25T16-59-14-869Z`, a scoped `cargo test -p arc-daemon --no-fail-fast` that passed. Its changed-files list is only `worker_runtime.rs`, the last delivery to this tree.

## Class → production-path test (runner result)

All tests use real daemons, built `arcctl` or an installed hook, and offline isolated fixtures. None inserts the expected rows directly.

| Classes | Test (binary) | Result |
|---|---|---|
| daemon.started | `audit_lifecycle::product::daemon_started_is_appended_on_real_daemon_startup` (transport_unit) | ok |
| daemon.stopped | `…::daemon_stopped_is_appended_before_graceful_shutdown` | ok |
| adapter.detected | `…::adapter_detected_follows_installed_claude_session_start` | ok |
| adapter.unhealthy | `…::adapter_unhealthy_follows_missing_session_identity` | ok |
| session.opened / closed | `…::session_opened_uses_a_redacted_identity_from_the_installed_hook`, `…::session_closed_uses_the_same_redacted_identity_from_the_installed_hook` | ok |
| job.classified/queued/admitted/completed/failed | `audit_job_security::production::job_classified_queued_admitted_completed_and_failed_follow_real_cli_transitions` | ok |
| security.denied | `audit_job_security::production::security_denied_for_real_cli_relay_without_observer_proof` | ok |
| policy.changed | `audit_resource::policy_changed_commits_with_switch_and_survives_restart` (traffic_policy) | ok |
| resource.pressure | `audit_resource::pressure::controlled_meter_pressure_is_audited_by_the_daemon` | ok (controlled source) |
| gc.candidate.found/protected, gc.delete.started/completed/failed | `audit_resource::reaper::reaper_gc_events_follow_protection_refusal_and_observed_process_outcome` | ok |

Restart immutability: the job, policy, pressure and Reaper tests above each compare earlier rows across a restart, and so does `audit_lifecycle::product::prior_audit_rows_remain_unchanged_after_activity_and_daemon_restart`. All passed. Binary totals in that run: transport_unit 70/70 (0.82 s), traffic_policy 13/13 (92.61 s), worker_runtime 169/169 (4.70 s), daemon lib 173/173. No new test binary was added.

## Inspected properties

- **Transactions.** `job.*` rows are written inside `transitions::{start,complete}`, `admission::{enqueue_governed,claim}` and `traffic::lifecycle::finish`, after the state write in the same transaction. Retries return before writing (`job.outcome` check), so no duplicate rows. GC classes are written in `arc_storage::reaper::decide` together with `gc_operations`. Policy uses a savepoint so `policy.changed` and the legacy row are written together. Rollback is tested: `storage::audit_and_job_mutations_roll_back_together…`, the trigger rejections inside the policy and Reaper tests, and `change_audit::tests::configuration_audits_roll_back_together…`.
- **Fail-open.** `daemon.*` and adapter writes are deadline-bounded, and their results are ignored or returned as error responses. Denial audits are capped at 100 ms (`stalled_audit_writer_does_not_delay_lifecycle_authorization_denial` passed). The hook observation has one 250 ms deadline over the authenticated `connect_until` (offline fail-open tests passed).
- **Redaction.** Payloads hold finite enums, opaque job IDs, the 64-hex session digest, a `peer_pid` and whitelisted operation names. The tests check that sentinel commands, paths, environment values, project names and raw session IDs are absent.
- **Genuine denial.** A byte-relay changes the kernel peer, so `job_ownership::authorize` rejects the real CLI's `job.start`. No job row is persisted and no child starts.
- **Reaper.** A completion is recorded only for a wrapper-accepted capability (`TERMINATION_CONFIRMED`). The capability is released only after the commit (`reaper.rs`; `failed_completion_write_keeps_accepted_capability_until_retry_commits` passed). A child that exits on its own gets no completion. Payloads assert no `reclaimed_bytes`, and the resource type is `managed_process`.
- **Pressure.** Rows carry `source:"meter"` from an injected Meter. This does not establish an OS-raised event, and POL-003/MET-007 must stay open.
- **Compatibility.** `POLICY_*` and `reaper.decision` rows are still written. Test selectors now name the legacy events explicitly.

## Findings

No blocking (CRITICAL/HIGH) defect was reproduced in the reviewed snapshot. **Verdict: WARNING.**

- **MEDIUM (job-security-events): governor release path emits no `job.admitted`.** `crates/arc-storage/src/jobs/traffic/governor.rs:208` `claim` launches a queued job without `admission::claim`. Its audit trail reads classified→queued→completed. Fix: call `transitions::audit_job(connection, Class::JobAdmitted, id, Some(json!({"mode":"governor_release"})), now)?` inside this transaction, and add an assertion to a governor journey.
- **MEDIUM (job-security-events): the classification hot path now waits on the writer.** `connection.rs` awaits `audit_job::classified` (up to `db_response_timeout`, 1.5 s) before it responds. Classification used to be DB-free; four `high_water` expectations moved from 0 to 1, and saturation now allows up to `db_queue+1`. Fix: spawn the append detached, or cap it at 100 ms as `denied` already is.
- **MEDIUM (audit-integration): SRS §14.5 retention is not enforced.** `crates/arc-daemon/src/retention.rs` never prunes `audit_events`. Append-only holds, but nothing establishes the 180-day GC boundary. Do not claim retention is enforced.
- **LOW (lifecycle-events).** Any same-user peer can submit `adapter.observe.v1` (`audit_lifecycle.rs:11`), with no rate bound and no proof that it came from the hook. `UnhealthyReason::InvalidSessionEvent` is never emitted.
- **LOW (resource-events).** `gc.candidate.found` is repeated on every newly recorded decision (`arc-storage/src/reaper.rs`, `record(Class::GcCandidateFound…)`). The pressure test's Warning step passes even if the Normal reset is missed (Warning ≠ Critical).
- **LOW (job-security-events).** `job.classified` has two forms: a connection-level row with no entity, and a per-job row. The order in `uncertain.rs` is sorted rather than asserted.

## Missing evidence (not a pass)

- The `arc-storage` unit tests at this tree are not observed after `uncertain.rs` last changed. The 14:14 run that covered them failed at fmt/Clippy, and later runs scoped only `arc-daemon`/`arc-cli`. `arc-cli` tests (`agent_hooks_claude` 48/48) passed at 16:12 with the final `claude.rs`.
- Not yet run on this tree: workspace `cargo clippy` and `cargo test --workspace`, the Bun list, desktop checks, coverage of at least 80%, traceability and the harness. The 16:59 runner deferred them to the final wave.
- ADR-003 may close, at 67/2/0/2, only after those final gates pass and integration updates `closing.md` and `traceability.md`. Neither is in this snapshot.
