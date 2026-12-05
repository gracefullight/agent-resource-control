# Phase 4 learning and foreground: wave-1 seam contract

Base 787ef7b6. Seams only: hooks return today's result. No crate added; no requirement narrowed.

## Frozen decisions
- **Switch** `traffic.foreground_priority` (`GovernorSwitchKey::ForegroundPriority`): default ON at revision 0, `ts(skip)`, in `POLICY` (adaptive, foreground, start_rate, learning). `is_phase4()` true, `is_learning()` false; not a gate key. Storage `learning/switch.rs`: CAS, one `policy.changed` row per change. `arcctl switch get|set`. TS: `PolicySwitchKey`, `POLICY_SWITCH_KEYS`, label "Prioritize Foreground Work". Still in `UNAVAILABLE_SETTINGS`; Lane A makes it work.
- **Units**: headroom = permille of static CPU+memory budgets (L0 0). Policy version = `policy_versions.id` (0 = none). `HostProfile{logical_cores, memory_bytes}`, installed once by the daemon (`learning::install_host_profile`): tuning override, else `arc_platform::host_profile::read()` (B).
- **Evidence**: optional `LearnedEvidence` fields, omitted when absent: headroom before/after, foreground wait, expected duration/completion, waiting start, `estimate_basis`, exploration budget before/after, policy version before/after, current and learned host profile, rebuild cost (CPU, wall).
- **Estimate**: `learning_effect::SavingsEstimate`, label `Estimated`, never a `SavingsReport`.

## Schema 0019 (`0019_policy_exploration.sql`, expand-only)
- `policy_versions`: id, policy_version, parent_id, signature_key, learned_state_json, host profile, active (one per scope), rolled_back_from, created_at.
- `policy_explorations`: signature, job_id, base/chosen window, l0_bound, seed_state (16 hex), budget before/after, outcome explored|budget_exhausted|refused, refused_reason, policy_version, pressure, sample_count, confidence, decided_at_ms. CHECK: chosen ≤ l0_bound; `explored` needs Normal pressure and spends budget.
- Host-profile columns on `policy_learning_stats`, `policy_adaptive_windows`.
- `policy_rebuild_costs`: candidate_key, job_kind, sample_count, estimate CPU millis/wall ms, confidence, host profile, fallback_reason, policy_version, updated_at_ms.
- `policy_foreground_state`: scope, headroom ≤ bound, sample_count, wait estimate, confidence, pressure, fallback_reason, policy_version, last_step_at_ms, host profile, updated_at_ms.
- Every new table has nullable `detail_json`. Pins 18→19: storage, doctor "Version 19", future tests at 20, step-back `UNDO` 19, retention undo.

## Reasons (final text in the two message files)
`LearningReason` adds `foreground_headroom_raised`, `foreground_headroom_lowered`, `expected_time_backfill`, `exploration` (both decision reasons), `budget_exhausted`, `policy_rolled_back`, `host_profile_rescaled`, `host_profile_low_confidence`, `rebuild_cost_ordered` (change reasons). All project to admit/admitted. `FallbackReason` adds `foreground_wait_regression` (not for 0018 CHECK-listed columns).

## Tuning keys and owners (`tuning.rs`; lanes read only)
A: `foreground_step_permille` 50, `foreground_bound_permille` 250, `foreground_interval_ms` 10 min, `foreground_min_samples` 5, `static_{build,test,lint,typecheck}_duration_ms` 5m/2m/30s/60s, `backfill_confidence_threshold` 0.8.
B: `exploration_budget` 4, `exploration_seed`, `exploration_confidence_threshold` 0.9, `host_logical_cores`+`host_memory_bytes` (both or neither), `rebuild_cost_min_samples` 3.
All keys fit 4096 bytes (test `a_file_with_every_key_fits_the_limit_*`).

## Ops/CLI/bridge (`learning_dispatch.rs`; connection.rs unchanged)
- `policy.rollback {expected_version}`: IMMEDIATE transaction, committed; `ROLLED_BACK|CONFLICT|NO_PREVIOUS_VERSION`. Older daemon: `UNSUPPORTED_CAPABILITY` → `POLICY_ROLLBACK_UNSUPPORTED`. `arcctl policy rollback --expected-version N [--json]`.
- `meter.jobs_per_core_hour {range, end_ms}` (trend window): `measured_jobs / cpu_core_hours`, null when core-hours are zero or unknown. `arcctl meter core-hours`.
- `meter.learning_effect`: `before_after` (split, version ids, five metrics with sample counts) and `savings_estimate` (label, basis, inputs, static_l0 vs learned). `arcctl meter learning-effect`.
- Tauri `meter_jobs_per_core_hour`, `meter_learning_effect` (verbatim). TS: `learning.types.ts`, new `learning-effect-{contract,client}.ts`.

## Hooks (identity in wave 1)
- `scheduling::select`: `foreground::preference_active` gates the foreground preference; `backfill::permits` may veto a short-job/backfill pick.
- `admission::try_grant`: decided policies pass `foreground::headroom`.
- `learning::admission::learn`: `exploration::explore`, then `host_profile::apply`.
- `observe` (learning ON): completion → `foreground`, `rebuild_cost`, `versions`; running → `foreground`.
- `sweep/cache/pass.rs::record` → `rank::learned` before `order`.

## Learning module paths (`LEARNING_PATHS`, `learning_isolation/paths.rs`)
arc-policy `learning/{foreground,backfill,explore,host_profile,rebuild_cost}.rs`; arc-storage `learning/{foreground,backfill,exploration,versions,rebuild_cost,host_profile,effect,estimate}.rs`, `meter_core_hours.rs`; `arc-platform/src/host_profile.rs`; `sweep/cache/rank.rs`. No learning module elsewhere.

## Safety-envelope matrix (§11.6; one failing-capable named test per cell)
| Bullet | A foreground/backfill | B bandit/rollback/profile/rebuild |
|---|---|---|
| No learned admit under Critical | headroom/backfill | exploration |
| In [1, L0], one step per interval | headroom in [0, bound] | explored window ≤ L0 |
| Low confidence never raises concurrency | no headroom lowering | no exploration/rescale-up |
| Anomaly → L0 with fallback_reason | `foreground_wait_regression` | regression → L0 |
| learning OFF freezes updates | headroom frozen | no exploration/version/cost update |
| No learned decision kills a running job | no signal | no signal |
Lane C writes no learned value; it asserts Estimated, never measured.

## Tests with measured durations (warm run on this host)
`policy_foreground` 0.95 s, `policy_exploration` 0.64 s, `meter_learning_effect` 0.52 s, `registered_commands::phase4_learning_effect` 0.10 s; storage `learning::tests::foreground_priority_defaults_on_*`.

## Ownership (wave 2; one owner per file)
| Task | Files |
|---|---|
| task-2a Lane A | `arc-storage/src/jobs/traffic/**`; `arc-storage/src/learning/{foreground,backfill}.rs`; `arc-policy/src/learning/{foreground,backfill}.rs`; `arc-cli/tests/policy_foreground.rs`+`/*`; `apps/desktop/src/settings/**`; `dashboard/decision-explanation.tsx`; `apps/desktop/tests/dashboard.test.ts` |
| task-2b Lane B | `arc-storage/src/learning/{admission,observe,exploration,versions,rebuild_cost,host_profile}.rs`; `arc-storage/src/adaptive_windows*`; `arc-policy/src/learning/{explore,host_profile,rebuild_cost,adaptive}.rs`; `arc-platform/**`; `arc-daemon/src/sweep/cache/**`; `arc-daemon/src/db_worker/resource_samples.rs`; `arc-cli/src/policy/rollback.rs`; `arc-cli/tests/policy_exploration.rs`+`/*` |
| task-2c Lane C | `arc-storage/src/meter_core_hours.rs`; `arc-storage/src/learning/{effect,estimate}.rs`; `arc-cli/src/meter/{core_hours,learning_effect}.rs`; `arc-cli/tests/meter_learning_effect.rs`+`/*`; `apps/desktop/src/dashboard/**` except the two message files and `decision-explanation.tsx`; `bridge/learning-*.ts`, `learning.types.ts`, new bridge modules (not `client.ts`); `apps/desktop/tests/{meter,contracts,bridge-client}.test.ts`; `registered_commands_support/phase4_learning_effect.rs` |

No wave-2 writer: migration 0019, `arc-ipc/**`, `learning_dispatch.rs`, `learning_tuning.rs`, `learning.rs`, `learning/switch.rs`, `reason.rs`, `tuning.rs`, `learning_isolation.rs`+`/paths.rs`, `policy-messages.ts`, `decision-explanation-messages.ts`, `policy-contract.ts`, `policy.types.ts`, `src-tauri/src/**`, `registered_commands.rs`, schema pins, shared fixtures (`policy_daemon.rs`, `memory_pressure_daemon.rs`, `sweep_daemon.rs`): needs go to integration (task-3). Integration alone writes `closing.md`/`traceability.md`; QA alone `qa.md`.
