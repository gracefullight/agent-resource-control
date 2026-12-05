# Phase 4 self-tuning: wave-1 seam contract

Base: HEAD c95a0c88. Seam only: every hook has a static-L0 default, so admission, records and replies equal today's. No new external dependency (arc-policy gains the workspace crates arc-detector and serde_json).

## Frozen decisions
- **WorkloadSignature** (`arc_policy::learning`): `{class: TrafficClass, tool_family: ToolFamily, project_key: Option<64-hex>, os_arch}`. `derive(classification, project_key)` maps the class exactly as `arc_traffic::decide` (short jobs only) and the family from the detector `Reason` (closed enum, `UNKNOWN`). `os_arch` = `consts::OS-ARCH`. `key()` = `CLASS|FAMILY|<digest or ->|os-arch`: never a vendor, path or command (unit test `commands_that_differ_only_in_vendor_or_raw_path_share_one_signature`). Storage reads the digest from `jobs.project_key`.
- **Gate**: `LearningGate{learning_enabled, adaptive_enabled}`, `learning_active()`, `adaptive_active()` = both ON. `arc_storage::learning::gate(c)` reads both switches in the caller's transaction.
- **Switches**: `GovernorSwitchKey::{LearningEnabled "learning.enabled", TrafficAdaptive "traffic.adaptive"}`, default ON, `ts(skip)`, `is_learning()`, not `is_sweep()`; `LEARNING`, `POLICY = [traffic.adaptive, traffic.start_rate_control, learning.enabled]`. Storage `learning/switch.rs`: CAS without receipt, one `policy.changed` row per change. `arcctl switch get|set` accepts them.
- **Tuning**: `PolicyTuning` (alpha 0.3, 32 buckets to 64 GiB, min_samples 5, confidence 0.8, penalty 1.5, hysteresis 3, interval 10 min, regression window 10, failure delta 0.2, swap 512 MiB). The daemon reads `ARC_POLICY_TUNING_FILE` (absolute path, JSON subset, ≤4 KiB) once at startup (`db_worker/learning_tuning.rs`) and installs it into `arc_storage::learning::tuning()`; an invalid file stops startup. Never a UI or CLI input.
- **High = `MemoryPressure::Warning`**; no new variant.
- **Swap injection**: `arc-pressure-daemon-fixture` reads the optional `ARC_SWAP_CONTROL` file (decimal bytes, else Failed). Unset: SystemSource as before.
- **L0 safe bound**: `l0_window_bound(policy, class)` = class reservations the static budget fits, never below the static window (default: Build 1, Test 2). Initial adaptive window = static window.
- **Reasons**: additive negotiated `LearningReason` {`learned_estimate`, `window_shrunk`, `window_grown`, `reservation_raised`, `fallback_l0`, `learning_disabled`} in `NegotiatedReason::Learning`. `DecisionReason` gains no variant (protocol-1 and v1 replies get `projection()`: admit/admitted, wait/class_window or preserve/running). `FallbackReason` {`under_prediction_critical`, `failure_rate_regression`, `swap_growth_regression`, `invalid_learned_policy`}.
- **Evidence**: `LearnedEvidence` (policy_version `arc-l1-learning-v1`, signature, sample_count, confidence_permille, estimate/p95 memory, cpu millis, reservation and window before/after, fallback_reason, pressure; null never 0) in `policy_decisions.learned_evidence_json`. `policy::learned::record` writes it, and `fairness::keep` re-records a learned grant. `learning::audit(c, reason, evidence, now)` writes one `policy.changed` row, entity `policy.learning`, plus `POLICY_LEARNED_CHANGED`.
- **Accepted policy versions** (TS `ACCEPTED_POLICY_VERSIONS`): decisions keep `macos-memory-pressure-v1`; evidence carries `arc-l1-learning-v1`. A learned decision projects to existing reasons in `policy.job`, so it never renders Unknown.
- **Migration 0018_policy_learning** (expand-only): `policy_learning_stats`, `policy_prediction_errors`, `policy_job_observations`, `policy_adaptive_windows` (`window_size`), `policy_decisions.learned_evidence_json`. Pins 17→18 updated (storage, daemon doctor "Version 18", step-back UNDO 18, retention undo).

## Hooks (call sites wired)
- Admission: `jobs/traffic/admission.rs::try_grant` → `learning::admission::apply` after the Critical hold. Composition is frozen: no signature → static; learning OFF → static + `learning_disabled`; else Lane A `learning_stats::estimate` and (adaptive ON) Lane B `adaptive_windows::window` return `Proposal::{Static, Learned, Fallback}`. Window clamped to [1, L0 bound]; an invalid policy → static + `invalid_learned_policy`. `Attempt::record_wait/record_admit` record.
- Completion: `db_worker/resource_samples::finalize` → `learning::observe::completion` (learning ON only; may run twice per job, so be idempotent).
- Running sample: `resource_samples::write` → `observe::running` with tree RSS, peak and `HostSample{swap_used_bytes, memory_pressure}` from the Meter snapshot. Lane A's handler always runs; Lane B's only while adaptive is active. Hooks run in a savepoint and never lose the Meter row.

## Typed reads (`learning_dispatch.rs` under `policy_dispatch`; connection.rs unchanged)
- `policy.learning_stats` → `learning_stats::read` → `arcctl policy learning --json` (Lane A).
- `policy.adaptive_windows` → `adaptive_windows::read` → `arcctl policy windows --json` (Lane B).
- `meter.trend` `{range, end_ms}` → `rollup_trend::read` → `arcctl meter trend --range R [--end-ms N] --json` (Lane C). Buckets: Hour 60×minute, Day 24×hour, Week 7×day, Month 30×day; UTC epoch-aligned; end rounded up to a bucket; no row = null.
- Tauri (`bridge/learning.rs`, `commands/learning.rs`): `policy_switch_get/set` (POLICY keys, §15.7), `meter_trend`, `traffic_decision_history` (raw reasons and evidence). TS: `learning.types.ts`, `learning-contract.ts`, `learning-client.ts`.

## Tests (one seam each, durations measured)
`policy_learning` 0.24 s, `policy_adaptive` 1.83 s, `meter_trends` 1.71 s; shared `tests/fixtures/policy_daemon.rs`. Binary `arc-load-fixture <rss_bytes> <cpu_millis>`.

## Ownership (wave 2; one owner per file)
| Task | Files |
|---|---|
| task-2a Lane A | `arc-policy/src/learning/cost_model.rs`+`/*`; `arc-storage/src/learning_stats.rs`+`/*`; `arc-cli/src/policy/learning.rs`; `arc-cli/tests/policy_learning.rs`+`/*`; `arc-cli/tests/fixtures/load_child.rs` |
| task-2b Lane B | `arc-policy/src/learning/adaptive.rs`+`/*`; `arc-storage/src/adaptive_windows.rs`+`/*`; `arc-cli/src/policy/windows.rs`; `arc-cli/tests/policy_adaptive.rs`+`/*` |
| task-2c Lane C | `arc-storage/src/rollup_trend.rs`+`/*`; `arc-cli/src/meter/trend.rs`; `arc-cli/tests/meter_trends.rs`+`/*`; `apps/desktop/src/**` (Settings/nav files, `desktop-application.tsx`, policy/traffic panels, meter view and chart, `policy-messages.ts`, `policy-contract.ts`, `policy.types.ts`, `learning*.ts`; not `client.ts`); `apps/desktop/tests/{dashboard,meter,contracts,bridge-client,lifecycle}.test.ts` and fixtures; `src-tauri/tests/registered_commands.rs` + new `registered_commands_support/*` |

All other files have no wave-2 writer, including migration 0018, `learning.rs`, `learning/{admission,observe,switch}.rs`, `policy/learned.rs`, `admission.rs`, `resource_samples.rs`, `job_process_meter.rs`, `learning_dispatch.rs`, `arc-ipc/**`, `arc-policy/src/learning/{signature,gate,reason,tuning}.rs`, `policy_daemon.rs`, `memory_pressure_daemon.rs` and `src-tauri/src/**`. A needed change goes to integration (wave 3). Integration alone writes `closing.md` and `traceability.md`; QA alone writes `qa.md`.
