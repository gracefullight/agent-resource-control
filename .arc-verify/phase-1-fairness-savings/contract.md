# Phase 1 Traffic, vendor and savings contract

Tree `82f6f2c25121bd1db438542aa8537d7d4b84d793`; rows Partial. Seams aren't acceptance.

## Traffic

Preserve coordinator, budgets, class windows, permits and project fairness.
Negotiate `traffic.scheduling.v1`. Wrapper compares `tcgetpgrp` to `getpgrp`:
`ForegroundSignal` equal=foreground, different=background, failure=unknown.
Terminal presence or absent vendor proves nothing. Carrier: `JobRequest::Enqueue.scheduling: Option<scheduling::SchedulingFields { foreground }>`
(strict, omitted if `None`). `exec/governor.rs` sends it only after the
capability; legacy `exec/traffic.rs` and unnegotiated peers send `None` =
protocol-1 bytes/order, as `Unknown`. Not `UsageFields`. Until the lane advertises, `jobs/traffic/admission.rs` rejects
`Some` as before; the lane replaces that guard and stores the signal. Authenticate
the enqueue owner; never pass a keyless barrier.

Compose project turns with earliest mutually admissible `(project,vendor)` FIFO
representatives. At most one earlier-vendor grant after another vendor queues,
except when an unattributed same-project FIFO barrier and an intervening project
turn require two such grants. Test within and across projects, including that
exception. Prefer verified foreground to agent background.
Cap foreground, short-job aging and backfill at two grants before the waiter or
head's turn. Check budgets transactionally.
Backfill: hold a valid permit, queue a head fitting total but not remaining
capacity, then fitting jobs; release and observe the head. Observe queue,
reasons, grants, starts, releases and budgets; children start once or are
cancelled first. Installed hooks, built CLI, real daemon and offline
tools exercise `trf_013_item_2_vendor_bound`,
`trf_013_item_3_verified_foreground`, `trf_013_item_4_aging`, `trf_013_item_5_backfill`.

## Vendor resources

Negotiated v2/v3 summaries for `[now-24h,now)`; show range, units, basis,
quality. Sum canonical-root CPU and writes; maximum sampled per-job memory, not
concurrent peak. Count nested jobs without duplicate usage; exclude remote from
local totals; keep unknown vendor. Sessions need observed state, else
unavailable. No currency. `meter_vendor_resources()` /
`DesktopClient.meterVendorResources()` return `Received<VendorResources>`.
Old peers: bridge permit/deadline, `client::advertisement::holder`
matched to continuity PID. `VendorResourcesReadState.read` feeds its
panel. `dec_010_item_2_vendor_cost` recomputes CPU, peak, writes and counts via
installed Claude Code, Codex and Cursor hooks, real daemon, offline jobs and the
registered desktop bridge.

## Savings

`arcctl meter savings observe --mode off|on --scope <scope> -- <argv>` runs one
explicit workload once, direct off or through ARC on. A monotonic observer
times spawn to exit; on includes queue/wrapper overhead. Record wall interval,
positive elapsed ns, outcome and `monotonic_spawn_to_exit_wall_time` basis.
Store bounded digests of length-delimited argv, executable, cwd and scope, not
raw inputs. Reject malformed
IDs/digests, reversed times, unknown outcomes, unsafe integers.

`meter.savings.record` writes immutable `ComparisonObservation` on the single
authenticated writer; identical retries are idempotent, conflicts fail. Reuse
append-only `audit_events`, type `savings.observation.v1`, redacted JSON <=4096
bytes, latest lookup <=128 rows; no deletion or migration. Failed recording
never reruns. `meter.savings.compare` takes two IDs;
`meter.savings.latest` reads the latest pair. CLI compare, `meter_savings()`
and `DesktopClient.meterSavings()` negotiate first; old peers are unavailable.

Require off/on, equal workload/scope digests, basis and outcome. `saved_ns =
off.elapsed_ns - on.elapsed_ns`; `saved_percent = 100 * saved_ns /
off.elapsed_ns`. Keep negatives; label **Estimated** with observations,
interval, scope, sample and basis, never causal. Missing, mismatched, expired or
invalid evidence is Unavailable. Recorded `gc_operations` reclaim bytes are
**Measured** over `[from_ms,to_ms)` with counts and quality; footprint delta is
not reclaim. `managed_exec::phase1_savings::usage_summary::phase1_savings::dec_010_item_3_estimate` recomputes matched via real daemon and built CLI; missing/mismatched, negative/unavailable desktop.

## Ownership

Exclusive file ownership for the lane wave. `C=crates`, `D=apps/desktop`,
`T=D/src-tauri`; `{}` alternatives; `/**` descendants.

* Traffic: `C/arc-traffic/src/**`, `C/arc-policy/src/**`,
`C/arc-storage/src/jobs/traffic{.rs,/**}`, `C/arc-ipc/src/traffic/**`,
`C/arc-ipc/src/jobs/usage.rs`,
`C/arc-daemon/src/{traffic_*.rs,db_worker/traffic*.rs,db_worker/traffic/**}`,
`C/arc-cli/src/exec{.rs,/**}`, `C/arc-daemon/tests/project_fairness/phase1_fairness{.rs,/**}`,
`docs/managed-exec.md`; alone `C/arc-storage/{src/migration.rs,migrations/**}`.
* Vendor: `C/arc-storage/src/usage_summary{.rs,/**}`,
`C/arc-daemon/tests/usage_summary/phase1_vendor_resources{.rs,/**}`,
`T/src/{bridge,commands}/vendor_resources.rs`,
`T/tests/{registered_commands_support,daemon_bridge_support}/phase1_vendor_resources.rs`,
`D/src/bridge/vendor-resources*.ts`, `D/src/dashboard/vendor-resources-*.ts{,x}`,
`D/tests/fixtures/vendor-resources-cases.ts`.
* Savings: `C/arc-ipc/src/meter/savings.rs`, `C/arc-storage/src/savings{.rs,/**}`,
`C/arc-daemon/src/savings_{dispatch,advertisement}.rs`, `C/arc-cli/src/meter/savings{.rs,/**}`,
`C/arc-daemon/tests/usage_summary/phase1_savings{.rs,/**}`, `T/src/{bridge,commands}/savings.rs`,
`T/tests/{registered_commands_support,daemon_bridge_support}/phase1_savings.rs`,
`D/src/bridge/savings*.ts`, `D/src/dashboard/savings-*.ts{,x}`, `D/tests/fixtures/savings-cases.ts`.

Contract sole writer, frozen for lanes: `C/arc-cli/src/meter{.rs,/usage/advertiser.rs}`;
`C/arc-daemon/src/{capability_advertisement,policy_dispatch,db_worker/policy}.rs`;
`C/arc-daemon/tests/{managed_exec.rs,project_fairness.rs,usage_summary{.rs,/traffic_fixture.rs}}`;
`C/arc-ipc/src/{client.rs,client/advertisement.rs,meter.rs,traffic.rs}`;
`C/arc-storage/src/lib.rs`; `T/src/{bridge,commands,lib}.rs`;
`T/tests/{daemon_bridge,registered_commands}.rs`; `D/src/bridge/{client,types}.ts`;
`D/src/dashboard/{desktop-{dashboard.tsx,meter.tsx,refresh-{controller,state}.ts},selected-job-detail-read.ts}`;
`D/tests/{meter.test.ts,fixtures/desktop-test-harness.ts}`; and every other
non-lane file whose only change is `scheduling: None`/`_` in an `Enqueue`.
Integration owns other shared registries, manifests, lockfiles and
`docs/requirements/{closing,traceability}.md`; QA owns `qa.md`. No new Bun test file or extra evidence. Repair owned failures.

Seams: `phase1_fairness::seam_traffic_policy_rejects_an_impossible_reservation`,
`phase1_vendor_resources::seam_vendor_query_preserves_range_and_legacy_grouping`,
`phase1_savings::seam_savings_uses_recorded_elapsed_and_outcome`; carrier
`traffic::scheduling::tests`. Native slots `registered_commands`,
`daemon_bridge`; fixture `meter.test.ts`. 

## Fixtures and review

Cleared env, temporary HOME, explicit config and forwarded `LLVM_PROFILE_FILE`;
use `tests/support/instrumentation.rs` for exact comparisons. Doctor pins
`Version 12`. Wait on observed states; watchdogs >=60s; kill/reap children on
every exit; separate EOF pipes per concurrent child. No ignored tests, E2E or
screens. Actors run focused checks; runner owns workspace tests, desktop,
coverage, traceability, harness and the 1,200s prewarmed budget. New test
binaries report duration and stay <15s; replayed checks allow 7,200s each.

Reviews reject unresolved mission findings, changed-line defects or owned-file
runner failures. Record full-run failures passing alone; reject after two
consecutive failures or one alone. QA reports its snapshot; reject only false
statements, omitted earlier production gaps or size/path violations; never rewrite it.

Serena unavailable; use scoped reads. Preserve `av.yaml` and untracked `.agents`.
