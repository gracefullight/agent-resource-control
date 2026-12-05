# Phase 4 self-tuning: independent QA (task-4)

Snapshot 7a86517d (tree cee2eff1) = task-1 + task-2a/2b/2c/2d + integration edits to closing.md, traceability.md, `arc-storage` learning/admission.rs. Read-only; QA ran no test. Corrected for final review 63159805's task-4 finding on the same snapshot, not from later deliveries; original kept as operator archive `qa-original-83978407.md` (sha256 83978407…). Runner passes: policy_learning 2/2 12.90 s, meter_trends 2/2, registered_commands 49/49 incl. `phase4_settings::*` (15-48-47Z); learning_isolation 4/4 (17-31-23Z); policy_adaptive 2/2 13.42 s (18-00-04Z); Bun 440/440 (18-38-51Z). Tests: **L** = `policy_learning` `l1_cost_model_…`; **S** = its `seam_learning_switch_…`; **A1** = `policy_adaptive` `at_pol_01_…`; **R** = `r013_…`; **T** = `meter_trends` `mtr_011_…`; **B** = src-tauri `phase4_settings::*`; **D**/**M** = dashboard/meter.test.ts; **U** = `arc-policy` `learning::adaptive::tests` (unit, no daemon).

## Rows
- **POL-002** 1-3: L folds 3 Builds (count 1-3, P95 ≥ peak, confidence 0.5 at 1); penalty value unit-only. 4: L key `BUILD|CARGO|<digest>|<os_arch>`. 5: learning_isolation.
- **POL-006** 1-3: L (P95 ≠ mean, cost_model.rs:116; static at 1 sample, Test waits; 3 audits). 4-5: L safety.rs:65-75, :135-136.
- **MET-028** 1-3: L static/learned rows, bytes and percent, `arcctl policy learning --json`, unknown null.
- **POL-010** 1-3, **AT-POL-03** 1-2: L (OFF Build static, `learning_disabled`, no row; ON resumes). Window freeze: A1 :63-95, observed through finalization.
- **TRF-016** 1-3: L safety.rs:82-114. **AT-POL-02** 1-2: L safety.rs:116-160; 3 EXTERNAL.
- **POL-005** 1: A1 shrinks 2→1 only for the combined case, overlap 2 + Warning + swap growth (:179-183, :252-275). Critical-only, swap-only and throughput-only shrink: U `outcomes_need_overlap…` (tests.rs:48-73) only. 2: A1 :104-130. 3: R round 1 (:353-360). 4: R :432-444. 5: ceiling A1 :207-216, floor A1 :238-247. 6: A1 audits.
- **POL-007** 1-3: R :446-489. LINT (`failure_rate_regression`, rate 1.0) and BUILD (`swap_growth_regression`, 600 MiB): window 1, previous 2, v3, `fallback_l0`, audit 2→1, served reason. Next Lint admit: reason `fallback_l0` **or** `learned_estimate` with the fallback reason. Unasserted: that admission's static reservation (`compose` keeps a learned estimate under a window fallback, learning/admission.rs:241-243, :292-298); any post-fallback Build admission; regression after a shrink (guard only after `window_grown`, adaptive.rs:193). Window return proved; full static L0 return not.
- **AT-POL-01** 1-2: A1 (`a` one Warning+swap sample, `b` repeated); 3 EXTERNAL.
- **TRF-011** 1: A1. 2: A1 learning OFF; R `traffic.adaptive` OFF: 2nd Test waits `class_window`, null evidence, learned TEST window 2 (:383-392). R never awaits the OFF Tests' finalization or reads state after them; "adds no observation" is unasserted. 3: `native_launch_races.rs:58` + L Critical hold. 4 EXTERNAL.
- **R-013** 1: R :406-444 is a sustained Warning streak after one grow inside the 1 h interval (window 2 v2, pending shrink 2, one audit): rate limit proved, alternating samples not; alternation is U `alternating_outcomes…` (tests.rs:108) only. 2: R round 1 + U. 3: A1 :104-110. 4: R :446-472.
- **AT-GUI-02** 1, 3, 4: D catalogue. 2: D ack/busy/rollback + B. 5: B.
- **MTR-013** 1-2: D explanation tests + fair-turn display test. 3: B seeded `window_shrunk`. Fair-turn grant under a learned reservation records no evidence (Blockers). Partial.
- **MTR-011** 1: T (seeded rollups); 2: B; 3: M (four ranges, gaps).
- **DEC-014**, **ADR-010**: L + A1/R + learning_isolation. **ADR-004**: D + `ARC_POLICY_TUNING_FILE` only + A1/R. **DEC-020**: D + R.
- **G-09** 1: as AT-GUI-02; 2: AT-GUI-01/03/04 tests; 3 EXTERNAL.
- **learning.enabled** 1-2: S; 3: L; 4: D + B. **traffic.adaptive** 1-2: R :379-404; 3: R static window used (no-observation unasserted); 4: D switch + B; D ack/rollback ran on learning.enabled only.

Untested HOST items: MTR-013 1-2 (fair turn); POL-005 1 (independent triggers); R-013 1 (alternation); POL-007 1-2 (static admission after fallback).

## §11.6 Safety Envelope
(a) L safety.rs:65-75, Critical → `wait memory_pressure`; holds because the hook runs after the L0 Critical hold.
(b) Ceiling A1 :207-216; floor A1 :238-247 (2d's guard-removal mutation fails it, Actor-reported); one step per interval R :432-444 under a sustained streak, alternation U only.
(c) L cost_model.rs:74-80; A1 :104-110.
(d) R window fallback + L safety.rs:119-133. Static reservation after a window anomaly unasserted.
(e) L safety.rs:135-136 + exit 0; A1 :262, :294-308.

## Cannot-fail and weak assertions
None cannot fail. Weak: R :484-489 accepts `learned_estimate`, so it passes without a static admission; A1 :218-223 accepts `learned_estimate`; R :375-377 comment "adds no observation" is unasserted; signature.rs:249-258 has no vendor input to `derive`; (a) proves hook order, not a learned-specific guard.

## §11.2, fixtures, UI
- §11.2: no external crate (Cargo.lock +`arc-detector`, workspace); no npm change. learning_isolation denies network/TLS/ML/Python crates in the arc-policy/arc-storage closure and scans 11 learning paths; two self-tests fail on mutated inputs. Limit: arc-daemon (tokio) outside the closure.
- Fixtures: built `arcctl exec`, real daemon; only pressure and `ARC_SWAP_CONTROL` injected; env_clear + HOME/PATH + `instrumentation::forward`; `eventually` 60 s watchdog; kill on drop.
- UI: D asserts no spinbutton, slider, number/range input in the document; the only `<input>` is the Sweeper root path.

## Carried-forward limits
- POL-007 fallback bypasses the per-interval limit by design (R: grow v2 → fallback v3 inside 1 h).
- Fair-turn grants: MET-028 `basis` reads `static`. One signature's cost fallback disables learned estimates globally. Paused-Governor jobs feed learning. policy_adaptive 13.42 s, policy_learning 12.90 s vs 15 s cap.

## Blockers (owner)
- **task-2b**: policy_adaptive.rs lacks production-path cases for POL-005 1 independent triggers, R-013 1 alternation, traffic.adaptive OFF state through finalization, and static admissions after both POL-007 anomalies; adaptive.rs:193 skips the regression check after a shrink above static.
- **task-3** (no wave-2 writer): learning/admission.rs:241-243/:292-298 keeps a learned reservation under window fallback; :100 records budget waits with no learned evidence; jobs/traffic/admission.rs:411-414 passes the polling job's learned policy to `fair_head::select` (scheduling.rs:251 judges other signatures with it); :466-474 fair-turn grant records no evidence (fix: pass the admit evidence to `fairness::record`, `policy/fairness.rs:61`); resource_samples.rs:161 requires a process tree, so jobs ending between tree samples never fold (POL-002/MET-028); closing.md credits POL-005, POL-007, R-013, MTR-011 HOST closures these tests do not prove.
- **task-2a**: learning_stats.rs:99 skips the later waited-CPU upgrade once an error row exists; :132 records the current EWMA, not the admission-time CPU prediction.
- **task-2c**: rollup_trend.rs:25-27 reads only `resource_rollups`, built after 72 h (rollup.rs:38, :62), so live Hour/Day (meter-trend-panel.tsx:47) miss recent samples; decision-explanation.tsx:83-89 labels a fallback 2→1 window "Unchanged"; use-confirmed-switches.ts:106-114 lets a stale refresh overwrite a newer acknowledged value; Settings keeps `telemetry.enabled` in its own store (settings-view.tsx:85) apart from telemetry-first-run-panel.tsx:109, so a startup opt-out can leave it showing ON.
- task-1, task-2d: none. No performance, customer or revenue effect is claimed.
