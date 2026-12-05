# Phase 4 learning/foreground: independent QA (task-4)

Snapshot: commit 6630f294, tree cf35fb6f (2a, 2b, 2c on task-1 output db1e8398; base 787ef7b6). Read-only; no gate run. `fg/`=`crates/arc-cli/tests/policy_foreground/`, `ex/`=`.../policy_exploration/`, `mle`=`.../meter_learning_effect.rs`.

## Rows (what the named tests assert)
- **TRF-010** 2, **`traffic.foreground_priority`** 1-3: `policy_foreground::seam_foreground_priority_defaults_on_and_changes_by_compare_and_set` (ON rev 0, CAS, one row per change). `priority::foreground_priority_off_gives_..._on_restores_the_preference`: OFF, verified foreground waits behind the agent job; ON, admitted first with `foreground_preference`. `priority::an_unverified_signal_never_jumps_the_queue_with_the_switch_on_or_off`. `dashboard.test.ts` "Prioritize Foreground Work is a working switch…": acknowledged OFF/ON, rollback on refusal, learning-OFF line.
- **POL-008**: `headroom::the_foreground_headroom_grows_one_step_per_interval_and_never_on_low_confidence`, `headroom::the_kept_headroom_serves_..._freezes_with_learning_off` (raise with evidence, clamp to bound 200, `foreground_wait_regression`→0, OFF freeze).
- **TRF-022**: `backfill::a_short_job_is_backfilled_only_when_its_expected_completion_fits_before_the_waiting_start`: learned P95 fit admitted `expected_time_backfill` with both times; static 24 h estimate waits, both times recorded.
- **`traffic.start_rate_control`** 3: `start_rate::start_rate_control_off_lifts_the_hold_and_on_restores_it_with_one_permit_and_one_start`.
- **POL-011**, **POL-012** 1: `ex/bandit.rs` `pol_011_explores_one_seeded_step_inside_the_safe_region_until_the_pol_012_budget_is_spent`: seeded SplitMix64 choice ±1 inside [1,L0], ledger and audit rows, `budget_exhausted`, Warning refusal, Critical hold, regression→L0, OFF freeze.
- **POL-012** 2: `ex/rollback.rs` `pol_012_rollback_restores_the_previous_learned_version_...` (CONFLICT, ROLLED_BACK 4→2, window 3→2 not L0, one audit row, no move inside interval, NO_PREVIOUS_VERSION); `pol_012_rollback_against_an_older_daemon_reports_unsupported_and_changes_nothing`.
- **POL-014** 2: same test, `host_profile` part: OS-read profile stored on versions; on a tuning-file profile of 1 core/1 GiB the window rescales down with `host_profile_rescaled` and both profiles; OFF frozen; exploration refused.
- **POL-009**: `ex/rebuild.rs` `pol_009_learned_rebuild_cost_orders_disk_pressure_cleanup_and_never_admits_an_unsafe_candidate`: OFF static order; ON learned CPU cost reorders and deletes in that order; failed producer → static tier with `producer_not_succeeded`; unowned cache kept.
- **MTR-017**: `mle::mtr_017_arcctl_core_hours_json_is_exact_on_seeded_completions_and_null_without_core_hours` (5 completed, 3 measured, 2.0 h, 1.5; zero CPU → null; empty → null); bridge `phase4_learning_effect::phase4_learning_effect_commands_serve_core_hours_before_after_and_the_estimate`.
- **MTR-016** 1, **POL-013** 1: `mle::pol_013_mtr_016_arcctl_learning_effect_splits_at_the_activation_and_labels_the_estimate` (split at the real `learning.enabled` OFF→ON, five metrics with counts, `Estimated` with basis); the bridge test (policy-version split, rolled-back-from); `meter.test.ts` (own "Estimated from learned model" subsection, "Not a measured saving", semantic table, No data, no improvement words/red/green); `contracts.test.ts` (`isSavingsReport` rejects the estimate; "Measured" label refused).

## Blocking findings
1. **TRF-022 fit rule cannot fail on the production path** (2a). `may_pass` (`arc-policy/src/learning/backfill.rs:138`) needs Learned AND fit. The only refusal in `fg/backfill.rs:88-107` is static-basis, refused by basis alone, and 24 h > 12 h also fails the fit. Removing either rule keeps it green; learned non-fit is only in unit `backfill.rs:208`. Fix: add a confident-learned candidate whose P95 ends after the waiting start and assert a wait with `estimate_basis` learned and completion > start.
2. **Host-profile rescale moves a window more than one step** (2b). `host_profile.rs:63` floors learned×ratio; `ex/rollback.rs:274-283` asserts 3→1 in one change, unit `host_profile.rs:129` asserts 4→2. No test holds "at most one step per interval" for host-profile scaling; the code contradicts it. Fix: step down at most one per `adaptive_interval_ms` and assert it, or a Chief ruling that a downward profile move is a safety return like the POL-007 fallback.
3. **Rollback under learning OFF: no gate, no test** (2b). `arc-storage .../versions.rs:167` switches versions and may move the stored window with `learning.enabled` OFF; no named test covers this bullet. Fix: refuse rollback while OFF (or freeze the window) and add an arcctl assertion.
4. **LEARNING_PATHS misses two new learned-decision modules** (origin 2a; fix by task-3, `paths.rs` has no wave-2 writer): `arc-storage/src/jobs/traffic/scheduling/expected.rs` (learned P95 backfill) and `.../admission/grant.rs` (headroom and backfill grants). A grep found no network/process/model calls. Fix: add both to `paths.rs` and set `listed == 29` (`learning_isolation.rs:463`).

## Assertions that cannot fail as stated (non-blocking)
- `ex/bandit.rs:118-129`: spacing loop; at most one explored row per signature in that phase, so `windows(2)` is empty.
- `ex/bandit.rs:43`: no stored window before the first fold, so `exploration.rs:106` returns early; the confidence gate is unexercised. The failing-capable low-confidence check is `ex/rollback.rs:301` (other profile ⇒ confidence 0), plus unit `explore.rs::exploration_stays_in_the_safe_region_and_is_seeded`.

## Production-path gaps (non-blocking unless the Chief rules otherwise)
- POL-009: the sweep clock shift (`ex/rebuild.rs:120`) and limits file (`:121`) are injections outside the pressure fixture and the tuning file. Ranking mixes learned CPU ms and tier wall ms (`rebuild_cost.rs:88`).
- MTR-017, MTR-016, POL-013: jobs, Meter reports, decisions, pressure audits and observations are inserted by the tests (`mle:96-118, 315-366`; bridge `:65-170`), as Lane C's spec allows; no test reads a job run through arcctl; closing must say "seeded".
- POL-008 lowering is unit-only (`arc-policy foreground.rs:274`). The TRF-022 Critical and OFF cases are not on the production path.
- `traffic.start_rate_control` is set through IPC `policy.set_switch` (`fg/start_rate.rs:27-53`), the Settings operation; `arcctl switch` lacks the key.
- `fg` priority/backfill/start-rate use `Mode::Production` (real host pressure): reliability risk.

## §11.6 envelope (failing-capable test per decision)
| Decision | Critical | [1,L0]/1 step | Low conf. | Anomaly→L0 | OFF freeze | No kill |
|---|---|---|---|---|---|---|
| Headroom | headroom.rs:169 | :89-92, :161 | :60-68 | :177-189 | :191-205 | :172, finish() |
| Exploration | bandit.rs:312 | :162-184, rate_limited | rollback.rs:301 | bandit.rs:319-347 | :352-369 | :370-380 |
| Rollback | rollback.rs:307-310 | :131-140, :166-183 | versions_tests.rs:179 | versions_tests.rs:179 | **none (B3)** | :226-233 |
| Rebuild order | n/a | n/a | rebuild_cost.rs:128 | rebuild.rs:156 | :123-134 | n/a |
| Host profile | rollback.rs:307-310 | **violated (B2)** | host_profile.rs unit | shared fallback only | rollback.rs:262-268 | :311-324 |

## Other checks
- Dependencies: no Cargo.toml/Cargo.lock/package.json change; in-crate SplitMix64; `arc-policy` has no libc; host profile via existing libc sysctl (`arc-platform/src/macos.rs`).
- Estimate: `SavingsEstimate`/`LearningEffect` types separate from `SavingsReport`; label always `Estimated`.
- Ownership: no no-writer file changed in wave 2. Outside the tables: `desktop-application.tsx` and `tests/fixtures/learning-effect-fixture.ts` (2c, panel mount and test fixture); `exploration_budget: 0` added to `policy_adaptive.rs`, `policy_adaptive/rate.rs` and `policy_learning/rig.rs` (2b, granted; no assertion changed).
- Sleeps: only polls under 60 s watchdogs (`fg/rig.rs:62`, `ex/rollback.rs:354`).
