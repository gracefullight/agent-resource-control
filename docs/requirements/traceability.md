# Amendment 13 requirement and acceptance-test traceability

Preceding update: `native-tool-families-2026-11-15`. Owner: native-go/backend-engineer, task-5 integration, using oma-backend. Accepted committed baseline: `6918f14acd866efd5acd8a0ae3225aad36eeb29c` (tree `432dd7d95613e4564af6cb0f97ebaf51c124aa84`); attempt 18's isolated input snapshot: `9beaa80450c3596d39da77467c7293527dcf0a98` (tree `98d9a2845fb0604398758ec1508a3aff8f9b3aa7`). Attempt 18's edits are uncommitted on that snapshot. Earlier attempts inspected snapshots `67a592e2930dfd45924a32cb0d5d8a5352784f7b` and `04c806213baeebd86c091ea4d8d5e42e4d4af00a`. The bounded macOS Go, SwiftPM and CMake/CTest additions are in the snapshot/integrated overlay, not the accepted baseline. The original Governor, cycle 22, Bun-script and Python provenance remains historical below. Current executable outcomes, failures and final-gate availability are recorded in [native gates](../../.arc-verify/native-tool-families/gates.json); independent lane QA is recorded separately in [qa.json](../../.arc-verify/native-tool-families/qa.json).

The preceding native-tool-family integration Actor inspected isolated snapshot `0428d2bcd22a1c1a8608d584c7b07f8fdc0ff56f` (tree `1857932b487e4d74243f45798801714f434e6bb4`). Its uncommitted evidence edits are not part of the accepted committed baseline. The integrated source overlay and supported receipts have input identity `6d6e57e7ce3fc8259c33470c4c96135ffcc39879198974d23c35f1b2bfd9298c`; the required next check will record whether `SKIP_COVERAGE` is unset in `target/av-runner/gates/harness.json`. The operator states that it was unset during prior supported checks.

The authoritative [SRS](ARC_SRS_2026-11-06.md) SHA-256 is `a8ef945251f9f3fd7c3e337d4efc77ff9914f95114212ca9e6c90ae2ce3e3d9e`. Its design-baseline “unimplemented” front matter and §24's aggregate ranges are not current completion evidence. This document expands every actual declaration: **165 requirements, 47 acceptance tests and 104 catalog entries = 316 primary rows**, plus 30 explicitly declared toggle keys and supplementary Governor clauses/case mappings. No original ID is invented for a prose clause.

The frozen [task-5 interface contract](../../.arc-verify/governor/contract.md#amendment-13-traceability-format-and-counts), [task-8 integrated receipt](../../.arc-verify/governor/integration.json) and its `task13RepairAttempt2` correction are consumed without modification. The current format requires `Complete`, `Partial`, `Pending` or `Blocked`; each primary row carries Source, one primary Phase, Status, Evidence and Cycle. Requirements and acceptance cross-references use their respective inventories. `None` always explains the unmapped obligation. Catalog IDs retain their separate inventory and related mappings.


## Partial-row reclassification outcome

Update `partial-reclassification-2026-12-08` changes status only. The owner ruled on 2026-12-08
(ARC #11) that the open case of each of the last four Partial rows is an
external condition that this host cannot provide, and that the rows are to
be recorded as Blocked on that condition rather than left Partial. No test,
product code or evidence was added for them and no external case was run.
Each row keeps the passing evidence it had; its open case is now marked
EXTERNAL in the [closing record](closing.md#owner-reclassification-of-the-last-four-partial-rows).

- VND-009 (Requirements, Phase 2): items 1-2 pass for ten of the 11
  vendors. The Kiro part needs a tool-call id in Kiro's documented hook
  payload, which Kiro does not publish.
- POL-003 (Requirements, Phase 1): item 2 needs a Critical memory-pressure
  event raised by the OS itself, so a host whose memory the run may
  exhaust or administrator rights to simulate OS pressure. The existing
  tests inject the Critical reading; actual macOS sampling observed Normal
  only.
- MET-007 (Catalogs, Phase 1): item 2 needs a Warning or Critical level
  raised by the OS itself, the same condition as POL-003 item 2.
- SAFE-006 (Requirements, Phase 3): the other-filesystem half of item 4
  needs a host where the test user can mount a volume at a fixture-owned
  directory, the prerequisite already recorded for SWP-030 item 6.

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 0 | 0 | 18 |
| Phase 1 | 71 | 67 | 0 | 0 | 4 |
| Phase 2 | 43 | 32 | 0 | 0 | 11 |
| Phase 3 | 108 | 66 | 0 | 0 | 42 |
| Phase 4 | 44 | 31 | 0 | 0 | 13 |
| Phase 5 | 10 | 0 | 0 | 0 | 10 |

Phase 1 moves from 67/2/0/2 to 67/0/0/4, Phase 2 from 32/1/0/10 to
32/0/0/11 and Phase 3 from 66/1/0/41 to 66/0/0/42; Phases 0, 4 and 5 are
unchanged. All 316 primary rows are 218 Complete, 0 Partial, 0 Pending and
98 Blocked. The toggle table (26/0/0/4 of 30) and the clause table (7/0/0/1
of 8) are unchanged. No phase is declared finished: a Blocked row is not a
completed row, and each of the 98 still has an EXTERNAL case that nobody
ran. Earlier sections that say these four rows stay Partial describe their
own cycle and are kept as written.

## test-stability integration outcome

Cycle `test-stability` changes no requirement row. It runs on workspace HEAD
`1fa8d58c` over accepted product tree
`386193c7ee94aa837a4346001ff3070aeece828b`, and its lane and integration
edits are not in the accepted baseline. The
[contract](../../.arc-verify/test-stability/contract.md) records file
ownership, the cross-process seed cache, the named nondeterminism causes and
the measurements. Independent QA is written to
`.arc-verify/test-stability/qa.md` by its own task.

- Seed reuse: the daemon and desktop `traffic_native_tools` binaries share one
  seed cache under `target/traffic-native-tools/seed-cache`. In the
  workspace run of check `2026-12-07T22:28Z` the daemon binary (pid 7012)
  built each of the four Swift trees, the Go seed and the CMake seed once
  (`action=build`), and the desktop binary (pid 71097) reused all six
  (`action=reuse`), as in checks `2026-12-07T16:35Z` and `17:37Z`.
  `target/traffic-native-tools` held 0 KB afterwards; the governor Go seed
  persisted in `target/governor-go-seed` holds 73,108 KB, inside the 500 MB
  hygiene limit, and was reused in that run.
- Durations: the five workspace runs recorded before this cycle took
  1,224.6 s, 1,285.8 s, 1,209.5 s, 1,208.2 s and 1,188.4 s against the
  1,200 s gate, and the two native binaries took 174.4-255.6 s together.
  Check `2026-12-07T16:35Z` took 1,905.4 s because each native `settled()`
  could wait one 15 s idle Meter cadence; the daemon now installs its Meter
  hook before the first sample. Check `2026-12-07T17:37Z` took 1,402.8 s.
  Check `2026-12-07T22:28Z`, the newest passing check, took 1,376.0 s
  (under the runner's 1,500 s limit, over the 1,200 s gate); its two
  failures passed alone. Its native binaries took 88.48 s (daemon) and
  64.74 s (desktop), 153.22 s together; `process_attribution` 37.74 s,
  `meter_quality` 22.92 s, `traffic_python_tests` 22.69 s and 20.54 s,
  `traffic_bun_scripts` 30.35 s and 10.55 s, `managed_exec` 99.02 s,
  `traffic_cli` 52.42 s, `governor` 63.16 s and 15.35 s, `policy_adaptive`
  15.41 s, `project_fairness` 61.84 s and `daemon_bridge` 23.83 s.
  Binaries untouched this cycle grew without a recorded host load from the
  13:58 scoped check: `meter_readings` 15.00 to 28.36 s, `bounded` 25.26 to
  31.27 s and `traffic_policy` 23.09 to 26.81 s. The governor seed cut
  measured locally (warm median 67.0 to 56.1 s); of the daemon-binary cuts
  the runner confirms `project_fairness` and `daemon_bridge`, not
  `traffic_cli`. Neither the 1,000 s target nor the 1,200 s gate is claimed.
- Nondeterminism: the native-tool `settled()` wait and the governor
  `first_meter_pass` wait return only after a strictly later Meter
  `sequence` or an `attribution_frontier` row, each under a 60 s watchdog.
  Loaded runs of 10 on the final code: `governor` 10/10 (0/9 before) and
  `native_process_attribution_separates_proven_estimated_and_unattributed`
  10/10 (2/10 before). `policy_adaptive` (10/10 at HEAD, 9/10 for Lane B)
  scored 10/10 under the fixed burner recipe alone (median about 19.3 s,
  load 8-51) and 8/10 at load 126-252 from unrelated host work.
  `policy_adaptive/prepared.rs` serialises sibling CLI preparations, which
  removes that cause at the recipe load. At roughly 15-30 runnable
  processes per core a single starved CLI can still exceed the product's
  fixed 1.8 s fail-open budget, which stays unchanged, so that residual
  host-speed dependence is not claimed removed. The two failures exposed by
  the hook order, `lifecycle_tests` (late DB_BUSY frames) and
  `setup_lifecycle` (snapshot during the first hook pass), went from 8/10
  and 0/10 to 10/10 each. `reaper_global_off` failed in three runner checks
  because a concurrent status reconcile made the daemon reject a live
  wrapper's CLAIM (`NOT_STARTED`); 30/30 loaded runs pass after the fix.
  At check `22:28Z` one `managed_exec` status read got the daemon's
  by-design DB_BUSY reply; such reads now ask again only on DB_BUSY under a
  60 s watchdog. `sweep_global_off` failed once there and passed alone; it
  is recorded.
- Product code: `crates/arc-daemon/src/main.rs` bounds the runtime's
  blocking-pool wait at exit with the shutdown budget;
  `arc_meter::MeterWorker::start_hooked` lets the daemon install its Meter
  hook before the first sample; and `arc_storage::jobs::start` orders a
  CLAIM or ATTACH after a later committed observation instead of rejecting
  it, as the traffic path already does. All three keep fail-open behaviour,
  and the third restores it.
- Later checks: on the final code the runner's check `2026-12-08T00:10Z`
  passed `cargo test --workspace --no-fail-fast` outright in 1,455.0 s.
  After the port to `main`, the run of `2026-12-08T01:12Z` passed outright
  as well: 4,178 tests, none failed, 1,548.9 s in the test binaries, at
  load averages of 18 before and 50 after from unrelated host work. Both
  are over the 1,200 s gate, so it is still not claimed.
- Row and summary counts are unchanged. No customer, performance or revenue
  effect is claimed.

## Switch catalogue integration outcome

Cycle `switch-catalogue` finishes the SRS §15.5 global switch catalogue and
the §7.3 Governor OFF clauses in three lanes: Traffic switches and Governor
OFF on the job path (Lane A); Meter and login switches (Lane B); and the
cleanup summary with master precedence over destructive GC (Lane C). It
runs on workspace HEAD `3066fde3` over accepted product tree
`a6f13d71064174f43570f65ee7ed157155674b29`. The contract, the three lanes
and the integration edits are uncommitted on that workspace; none of it is
in the accepted baseline. The seam is
[contract.md](../../.arc-verify/switch-catalogue/contract.md), independent
QA is written to `.arc-verify/switch-catalogue/qa.md` by its own task, and
each HOST item's named test is in
[the outcomes](closing.md#outcomes-wave-3-integration). QA's two blocking
findings are resolved in this tree. B1 (installed-hook pass-through for
§7.3 L622 and L625, `governor.enabled` and the master row) was repaired by
task-2 with `Rig::tool_call`. B2 (`meter.enabled` item 3) is covered by the
wave-3 `pressure_alerts` `meter_paused` test.

- Complete (9): `governor.enabled`, `meter.enabled`, `traffic.enabled`,
  `traffic.detect_build`, `traffic.detect_test`, `traffic.detect_lint`,
  §7.3 L622, §7.3 L624, §15.5 `governor.enabled` master / default ON.
- Blocked (4), each with only EXTERNAL items left: `startup.daemon` and
  `startup.desktop` (a real login or launchd bootstrap; for the desktop
  item also a signed bundle or SMAppService; other platforms),
  `notifications.cleanup` (OS notification-centre delivery), §7.3 L625
  (Windows and Linux).
- No selected row has an untested HOST item. The desktop Settings view shows
  every §15.5 key as a switch and no "Not available in this version" text.
  No test touches the account's LaunchAgents or launchctl domain; only a
  launchctl stub is used. Nothing was published.
- Not selected: R-018 moves Partial → Blocked on an existing native-launch
  test (item 2). Its only remaining item is EXTERNAL.

Counts recomputed from the rows by `scripts/requirements/traceability.ts`;
the toggle and clause tables are counted by hand from their rows:

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 0 | 0 | 18 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 66 | 1 | 0 | 41 |
| Phase 4 | 44 | 31 | 0 | 0 | 13 |
| Phase 5 | 10 | 0 | 0 | 0 | 10 |

| Supplementary table | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| §15.5 toggle keys | 30 | 26 | 0 | 0 | 4 |
| Governor clauses | 8 | 7 | 0 | 0 | 1 |

Phase 0 moves from 22/1/0/17 to 22/0/0/18 (R-018 only); Phases 1-5 are
unchanged. The toggle table moves from 20/1/8/1 to 26/0/0/4 and the clause
table from 4/3/1/0 to 7/0/0/1. No phase is declared finished. The cycle
claims no performance, customer or revenue effect.

Workspace-test repair. Both final `cargo test --workspace` runs exited 101;
the second named `arc-cli --test governor`, `arc-cli --test policy_adaptive`,
`arc-daemon --test classification` and `arc-desktop --test
traffic_native_tools` (`registered_go_ordered_pairs`,
`registered_go_execution_semantics`). `classification`
`privacy::unix_endpoint_traps_substitutions_and_live_wal_never_receive_input`
panicked at `privacy.rs:12` when its canary scan read a file the live daemon
removed between listing and reading; the failure was reproduced. The scan now
skips only entries that vanish (`NotFound`), keeps every other I/O error
fatal and asserts that its root exists, so a persisted canary still fails it.
The other three targets pass alone on this host at load averages of 15-55 on
8 cores: `governor` 37/37 (three times), `policy_adaptive` 2/2 (six times)
and the two Go cases. The runner output kept no panic text for `governor` or
`policy_adaptive`. The Go cases' own witnesses describe the CLI's fixed
1.8 s preparation budget starting the tool untracked when the host is
saturated. These three are recorded under the flaky rule and unchanged.

## Phase 5 install and release integration outcome

Cycle `phase-5-install-release` opens Phase 5 (Stable 1.0 Release, SRS
L3186-L3194) on macOS in three lanes: ARC's own consented install, user
LaunchAgent, least-privilege mode and complete uninstall (Lane A); release
manifest and verification on the existing VND-016 SHA-256 and Ed25519 code,
with per-vendor install routes and a working offline local fallback for all
11 vendors (Lane B); and the native power/thermal learning input with the
per-platform resource-control capability read (Lane C). Workspace HEAD
`59376024` over accepted product tree
`a38bfc3da71e1e228775311c70a8f412c89a67cd`; the contract, the three lanes,
their review repairs (task-7, task-8, task-9) and the integration edits are
uncommitted on that workspace and none of it is in the accepted baseline.
The seam is in
[contract.md](../../.arc-verify/phase-5-install-release/contract.md),
independent QA in
[qa.md](../../.arc-verify/phase-5-install-release/qa.md) (blockers B1-B4
repaired by task-8, task-9 and task-7), and each HOST item's named test in
[the Phase 5 closing lists](closing.md#phase-5-stable-release).

- Blocked (10 rows), each with only its EXTERNAL items left: NFR-016,
  NFR-017, NFR-024, NFR-028, DEC-023, G-08, G-10, ADR-012, R-017, R-019.
- No row has an untested HOST item. No test touches the account's
  LaunchAgents, launchctl domain, vendor configuration or signing identity;
  only a launchctl stub and a test Ed25519 key are used. Nothing was
  published, submitted, signed with a real identity or notarized.

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Scope inventory | Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- | --- |
| Requirements | Phase 5 | 4 | 0 | 0 | 0 | 4 |
| Acceptance | Phase 5 | 0 | 0 | 0 | 0 | 0 |
| Catalogs | Phase 5 | 6 | 0 | 0 | 0 | 6 |

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 66 | 1 | 0 | 41 |
| Phase 4 | 44 | 31 | 0 | 0 | 13 |
| Phase 5 | 10 | 0 | 0 | 0 | 10 |

Phases 0-4 are unchanged. Phase 5 moves from 0/1/9/0 to 0/0/0/10. No phase
is declared finished. No real login, real launchd bootstrap, real battery
transition, marketplace listing or live vendor session was used, and the
cycle claims no performance, customer or revenue effect.

## Phase 4 closeout integration outcome

Cycle `phase-4-closeout` closes the last Phase 4 rows with open HOST items
in three lanes: the proxy responsiveness probe and `arcctl bench
responsiveness` ON/OFF comparison (Lane A); the tray-only desktop with a
lazily created, destroyed-on-close WebView window and the tray memory
measurement (Lane B); and the `diagnostics.local` switch with a redacted,
rotated local log and the measured sample-to-render delay (Lane C).
Accepted baseline `2462a32c684b6e11912b22826a29a8a5c96afaa7` (tree
`68e404a5c62af9fc4568a579bda460d1dfbea9d5`). The integration task worked
on its task snapshot `f87e0479307672189b1fab3c0217bf13ad2e5931` (tree
`d9ff02260905b78c27c98f67999c0891ce8a2bc2`), which merges the contract and
the three lanes; its own edits are uncommitted on that snapshot, and none
of it is in the accepted baseline. The seam is in
[contract.md](../../.arc-verify/phase-4-closeout/contract.md); each HOST
item's named test is in [the other Phase 4 rows](closing.md#other-phase-4-rows).

- Complete (3 rows): MET-029, NFR-011, R-015.
- Blocked (2 rows), each with only its EXTERNAL item left: G-04 (item 2),
  NFR-006 (item 3).
- Switch rows (outside the 44): `diagnostics.local` Complete.
- Measurements are reported as measured on a runner or task fixture: the
  per-arm proxy latency (`interactive.response.latency_ms`), the tray-only
  `desktop.tray.rss_bytes` of a debug build, and the sample-to-bridge and
  sample-to-render delays. No test asserts that ARC ON is faster or better
  or bounds a latency or memory value.
- The window close now destroys the WebView, so the evidence text of the
  Phase 0 rows DEC-004 and AT-GUI-01 is updated to the current test; their
  status is unchanged.

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Scope inventory | Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- | --- |
| Requirements | Phase 4 | 29 | 21 | 0 | 0 | 8 |
| Acceptance | Phase 4 | 4 | 2 | 0 | 0 | 2 |
| Catalogs | Phase 4 | 11 | 8 | 0 | 0 | 3 |

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 66 | 1 | 0 | 41 |
| Phase 4 | 44 | 31 | 0 | 0 | 13 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Phases 0-3 and 5 are unchanged. Phase 4 has no Partial or Pending row, and
each of its 13 Blocked rows has only EXTERNAL items left, so Phase 4 has no
open HOST item; that is the precondition for opening Phase 5. No phase is
declared finished. No real user workload, live A/B, installed menu bar or
tray, human-perceived latency or live vendor session was used, and the
cycle claims no performance, customer or revenue effect.

## Phase 4 traffic and polish integration outcome

Cycle `phase-4-traffic-polish` continues Phase 4 (SRS L3174-L3184) in
three lanes: job identity, coalescing and supersession (Lane A); disk I/O
pressure and exclusive-resource collisions (Lane B); and localization,
contrast, backpressure and the Resource Pressure Alerts switch (Lane C).
Accepted baseline `a99630a0a5a759d9757da51eb08799ffdbba3f5f` (tree
`7ea98034c9f20992517c04553d0eb40e8b797107`). The integration task checked
its task snapshot `6e61452d3a258953b59f3cd8ce7468fbba84daa2` (tree
`1ae9e2dcfec37811ac469cd0b30a5ad39a6d8b77`), which merges the contract, the
three lanes with their review repairs (including the TRF-017 fix that a
database URL whose password holds `/`, `?` or `#` yields no claim) and the
integration's first-attempt edits; none of it is in the accepted baseline.
The seam is in
[contract.md](../../.arc-verify/phase-4-traffic-polish/contract.md); each
HOST item's named test is in
[the other Phase 4 rows](closing.md#other-phase-4-rows).

- Complete (5 rows): TRF-020, TRF-021, TRF-017, NFR-020, NFR-027.
- Blocked (2 rows), each with only its EXTERNAL item left: TRF-012 (item
  2), NFR-019 (item 3).
- Switch rows (outside the 44): `notifications.critical_pressure` Blocked
  on item 3 only.
- The integration wires the Lane B holds into queue-head selection
  (`jobs/traffic/fair_head.rs`, `scheduling.rs`): an entry held for
  `disk_io_pressure` or `resource_conflict` is neither the queue head nor
  a barrier, so jobs it does not concern are granted behind it
  (`admission_resources::trf012_trf017_a_held_job_never_stalls_unrelated_jobs_queued_behind_it`,
  which fails without the change). With no held entry the selection is
  unchanged.

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Scope inventory | Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- | --- |
| Requirements | Phase 4 | 29 | 20 | 2 | 0 | 7 |
| Acceptance | Phase 4 | 4 | 2 | 0 | 0 | 2 |
| Catalogs | Phase 4 | 11 | 6 | 1 | 2 | 2 |

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 66 | 1 | 0 | 41 |
| Phase 4 | 44 | 28 | 3 | 2 | 11 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Phases 0-3 and 5 are unchanged. No phase is declared finished. No real
user workload, OS-raised pressure event, real simulator, real database or
live vendor session was used, and the cycle claims no customer,
performance-benefit or revenue effect.

## Phase 4 learning and foreground integration outcome

Cycle `phase-4-learning-foreground` continues Phase 4 (SRS L3174-L3184) in
three lanes: foreground priority, learned foreground headroom, expected-time
backfill and the start-rate OFF path (Lane A); the constrained bandit,
exploration budget, policy version rollback, host profile and rebuild-cost
ordering (Lane B); and jobs per CPU core-hour, the Estimated savings and
the before/after-learning table (Lane C). Accepted baseline
`787ef7b670231e6dab93353aab056216be6a52c8` (tree
`c92e524eb5169a6f7794e9ae878e3aba8a904546`). The integration task (attempt 2) worked on
snapshot `d53f053121dc9ab3c00d64e28a7424521a226c49` (tree
`746fc5a4eaf84c6a82e6e3ccd0a6f0786597386c`), which merges the contract, the
three lanes and their repairs of QA findings B1-B3; its edits are
uncommitted on that snapshot and none of it is in the accepted baseline. The seam is in
[contract.md](../../.arc-verify/phase-4-learning-foreground/contract.md);
each HOST item's named test and the §11.6 Safety Envelope evidence of every
new learned decision are in [the other Phase 4 rows](closing.md#other-phase-4-rows).

- Complete (6 rows): POL-008, TRF-022, POL-011, POL-012, POL-009, MTR-017.
- Blocked (4 rows), each with only its EXTERNAL item left: TRF-010 (item
  3), POL-014 (item 4), MTR-016 (item 2), POL-013 (item 2).
- Switch rows (outside the 44): `traffic.foreground_priority` and
  `traffic.start_rate_control` Complete.
- The integration adds the two traffic files that consume learned
  estimates (`jobs/traffic/scheduling/expected.rs`,
  `jobs/traffic/admission/grant.rs`) to the `learning_isolation` source
  scan.
- TRF-022, POL-012 and POL-014 are cited only after the owning lanes
  repaired QA findings B1 (a learned non-fit wait on the production path),
  B2 (host-profile scaling one step per interval) and B3 (rollback refused
  while `learning.enabled` is OFF), verified from the code and assertions
  in the delivered tree.

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Scope inventory | Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- | --- |
| Requirements | Phase 4 | 29 | 15 | 4 | 5 | 5 |
| Acceptance | Phase 4 | 4 | 2 | 0 | 0 | 2 |
| Catalogs | Phase 4 | 11 | 6 | 1 | 2 | 2 |

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 66 | 1 | 0 | 41 |
| Phase 4 | 44 | 23 | 5 | 7 | 9 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Phases 0-3 and 5 are unchanged. No phase is declared finished. No real
user workload, OS-raised pressure event, second device or live A/B was
used, and the cycle claims no customer, performance-benefit or revenue
effect.

## Phase 4 self-tuning integration outcome

Cycle `phase-4-self-tuning` opens Phase 4 (SRS L3174-L3184): the L1 online
cost model with Learning OFF (Lane A), Adaptive Execution Windows with the
regression guard (Lane B), and the switch-only Settings, policy explanation
and Meter trends (Lane C). Accepted baseline
`c95a0c887f9900d3ee4df7efe21ca0ff090e7aea` (tree
`a415f56b5f8163fe8c724972bca82cb7399e1694`). Integration attempt 1 worked
on snapshot `b1fdce6fa55a1e90011187538ed9b0eb5b940c3c` (tree
`6d68726cd17ae33952524623b6d0456684ba4281`); attempt 2 worked on snapshot
`47f1659cb0a6d8cdafd3d224779d6c5e361ce9bd` (tree
`cee2eff13054fe31e10c08f51e2ed4aa579cf1a0`), which merges the contract, the
three lanes, task-2d and attempt 1. Attempt 2's edits are uncommitted on
that snapshot, and none of it is in the accepted baseline. The
[Phase 4 record](closing.md#phase-4-self-tuning-and-polish) maps each HOST
item of the selected rows to its named test, and
[the other Phase 4 rows](closing.md#other-phase-4-rows) lists every
remaining row. The seam is in
[contract.md](../../.arc-verify/phase-4-self-tuning/contract.md).

- Complete (16 selected): POL-002, POL-006, MET-028, POL-010, AT-POL-03,
  TRF-016, POL-005, POL-007, R-013, AT-GUI-02, MTR-011, MTR-013, DEC-014,
  ADR-010, ADR-004, DEC-020. MTR-013 closed after integration attempt 2
  made a fair-turn grant record its learned evidence beside the fairness
  reason (`policy::fairness::record`), proven by `arc-cli --test
  policy_fair_turn`.
- Blocked (4 selected), each with only EXTERNAL items left: AT-POL-02
  (item 3), AT-POL-01 (item 3), TRF-011 (item 4), G-09 (item 3).
- From existing named passing tests: TRF-014 Complete; G-07 Blocked
  (item 3); TRF-010 and POL-014 Partial.
- Switch rows (outside the 44): `learning.enabled` and `traffic.adaptive`
  Complete; `traffic.start_rate_control` Partial (item 3);
  `traffic.foreground_priority`, `notifications.critical_pressure` and
  `diagnostics.local` Pending (later cycles set the first two; cycle
  `phase-4-closeout` sets `diagnostics.local` Complete).

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Scope inventory | Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- | --- |
| Requirements | Phase 4 | 29 | 9 | 6 | 13 | 1 |
| Acceptance | Phase 4 | 4 | 2 | 0 | 0 | 2 |
| Catalogs | Phase 4 | 11 | 6 | 1 | 2 | 2 |

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 66 | 1 | 0 | 41 |
| Phase 4 | 44 | 17 | 7 | 15 | 5 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

The 20 selected rows give 16 Complete and 4 Blocked (C + B = 20); before
the four rows set from existing evidence, Phase 4 reads 16, 5, 19 and 4 of
44, as the goal requires. The six §15.5 switch rows are outside the 44 Phase 4 rows; TRF-014
is inside them. Phases 0-3 are unchanged. No phase is declared finished. No
real user workload, OS-raised pressure event, other platform or human
VoiceOver was used, and the cycle claims no customer, performance-benefit
or revenue effect.

Integration attempt 4 repaired two runner final-gate failures without
changing any row status above:

- GV-N08 (`arc-desktop --test governor`,
  `backlog::gv_n08_sqlite_writer_backlog_discards_prelock_normal_then_pause_releases_once`).
  It failed in the full run and again alone because the writer lock was
  held while the test waited on the Meter's Critical publication. A governed
  `arcctl exec` whose admission stays DB_BUSY past its fixed 1.8 s
  preparation deadline treats it as an outage and fails open
  (`TRACKING_UNCERTAIN`). Holding the lock 2.5 s after the run reached its
  enqueue reproduced exactly that `left: 1` failure. The test now publishes
  Critical under the lock before the run starts, waits on the
  `before_enqueue` checkpoint and its EOF, and only then checks, still
  under the lock, that no child started and no permit exists. The count and
  permit assertions are unchanged. It passed 10 runs alone, 5 runs under a
  load average of 8-10, and the full binary twice (13.8 s).
- Workspace duration (1209.5 s against 1200 s). Phase 4 binaries are bound
  by the 1 s active Meter cadence: `policy_learning` 12.7 s,
  `policy_adaptive` 12.0 s, `policy_fair_turn` 3.6 s and `meter_trends`
  1.7 s. Merging `policy_fair_turn` into another binary would exceed the
  15 s per-binary cap. The `arc-storage` unit binary (287 tests, 24.7 s in
  the run) spent most of its time in the kernel while every libtest thread
  created and migrated a fresh SQLite file (8 threads: 24.7 s wall, 123 s
  system; 2 threads: 11 s). A unit-test-only lock in `open_and_migrate`
  now serialises that step, so the binary takes 12.3-12.7 s. Every test
  still opens its own file through the production path, and races after
  the open are unchanged. Measured on this host: the binary was 23.2 s at
  the accepted baseline, so this is pre-existing cost, not a Phase 4
  regression.
  These are historical figures; the current workspace and per-binary
  measurements are in the [test-stability outcome](#test-stability-integration-outcome).

Integration attempt 5 addressed the duration gate again (1208.2 s against
1200 s; run-to-run noise had absorbed attempt 4's saving). Row statuses
are unchanged:

- `arc-cli --test traffic_scripts`, 42.8 s → 2.2 s on this host. In
  `diagnostics::optional_cli_diagnostics_preserve_negotiated_typed_facts_and_freshness`,
  76 CLI reads took about 1 s in total. The other ~36 s came from 18 legacy
  reads of Python and native-tool results: the legacy projection is
  UNKNOWN / UNRESOLVED_COMMAND, so `arcctl job diagnostics` probes
  `traffic.long-lease.v1.capabilities` once (TRF-019). The scripted peer
  never answered that probe, so each read waited out the CLI's 2 s
  deadline. The peer now refuses the probe with
  `UNSUPPORTED_CAPABILITY`, as a protocol-1 daemon does, and the test
  asserts that the probe arrives. Every other assertion is unchanged.
- The nine library crates set `doctest = false`. None has a doctest, and
  their nine empty rustdoc passes took about 10 s of the run.

### Traffic test registration repair

The desktop traffic wrappers still call the shared scenarios through the
registered Router. They now import the process cleanup helpers directly and
use `arc_desktop_suite_host` to import the Bun worker handshake and supervisor
without registering the daemon's imported CLI-hook tests. The production
CLI still runs the hooks. The process cleanup functions and test bodies are
unchanged. The CLI `arcctl`, daemon `traffic_cli` and desktop `daemon_bridge`
binaries retain all 469, 84 and 24 of their prior test names, respectively.

Package-qualified libtest inventories compare the binaries from the
2026-12-03 22:30 UTC runner with the rebuilt targets. Each removed desktop
name still appears in the corresponding daemon binary, and the six targets
have zero ignored cases.

| Cargo package | Target | Before | After | Prior runner seconds | Focused repair result |
| --- | --- | ---: | ---: | ---: | --- |
| `arc-daemon` | `traffic_native_tools` | 204 | 204 | 116.99 | 159 passed in 31.28 s and 2 synthetic checks passed in 2.23 s |
| `arc-daemon` | `traffic_bun_scripts` | 134 | 134 | 9.69 | 134 passed in 13.00 s |
| `arc-daemon` | `traffic_python_tests` | 153 | 153 | 22.50 | 153 passed in 24.66 s |
| `arc-desktop` | `traffic_native_tools` | 134 | 7 | 138.53 | 4 passed in 25.36 s and synthetic stream forwarding passed in 1.49 s |
| `arc-desktop` | `traffic_bun_scripts` | 147 | 20 | 66.17 | 20 passed in 33.71 s |
| `arc-desktop` | `traffic_python_tests` | 133 | 6 | 37.17 | 6 passed in 23.16 s |

The three desktop inventories drop 127 duplicate registrations each. The
four Python ordering cases appear by the same names in both packages and
retain their separate daemon-read and registered-Router assertions.

- Native tools retain `registered_cmake_execution_semantics`,
  `registered_cmake_ordered_pairs`, `registered_go_execution_semantics`,
  `registered_go_ordered_pairs`, `registered_swift_execution_semantics`,
  `registered_swift_ordered_pairs` and
  `registered_synthetic_swift_stream_forwarding`. Their checks cover native
  execution, ordered permits and byte-for-byte stream forwarding.
- Bun retains `registered_agent_hooks_claude_first_one_build_slot`,
  `registered_agent_hooks_claude_first_worker`,
  `registered_agent_hooks_cursor_first_one_build_slot`,
  `registered_agent_hooks_cursor_first_worker`,
  `registered_bridge_bun_script_first_one_build_slot`,
  `registered_bridge_cargo_first_one_build_slot`,
  `registered_bridge_injected_pressure_and_governor_preservation`,
  `registered_bridge_invocation_lifecycle_stdio_exit17`,
  `registered_bridge_lost_enqueue_start_finish_acknowledgments`,
  `registered_bridge_mixed_cpu_budget`,
  `registered_bridge_mixed_memory_budget_injected_estimate`,
  `registered_bridge_native_signal_and_running_cancellation`,
  `registered_bridge_nested_script_meter_lineage`,
  `registered_bridge_peer_replacement_retains_job_identity`,
  `registered_bridge_production_recovery`,
  `registered_bridge_real_tools_outputs`,
  `registered_bridge_repository_desktop_build_typecheck_lint`,
  `registered_bridge_two_typechecks_one_typecheck_slot`,
  `native_cancellation_before_enqueue` and
  `native_old_peer_and_absolute_hung_outage_bound`. Both outer hook tests
  still invoke their exact worker names and require a worker completion marker.
- Python retains `registered_python_execution_semantics`,
  `registered_python_lifecycle_and_compatibility`,
  `bun_then_python_one_test_slot`, `cargo_then_python_one_test_slot`,
  `python_then_bun_one_test_slot` and `python_then_cargo_one_test_slot`.
  The ordering cases still check the single shared TEST slot in both orders
  with each peer and read the diagnostics through registered commands.

The runner's offline precheck (`CARGO_NET_OFFLINE=true cargo fetch --locked`)
initially failed on `tauri-plugin-opener v2.7.3`. An online locked fetch
restored the cache and the same offline precheck passed with the operator
launcher's PATH. Nested tool discovery returned Bun 1.4.5 when the Actor
used its default Cargo entrypoint. The Bun and Python suites passed using
the installed Rust 1.95.0 Cargo binary with Bun 1.4.4 first on PATH. `Cargo.lock`, the
accepted QA snapshot, the diagnostics-peer fix and the governor backlog fix
match the retained delivery tree. The Phase 4 row statuses above are unchanged.

The focused desktop Bun and Python runs took 56.87 s combined. Their older
runner counterparts took 103.34 s, a 46.47 s difference across separate
runs. The native timings cover the non-SwiftPM selection and a separate
synthetic stream check. The previous workspace run took 1,472.3 s against
the 1,200 s limit. Its format, Clippy and fixed Bun commands passed, and the
runner accepted the workspace tests after four isolated flaky-target reruns.
The duration failure stopped final traceability, coverage and the
coverage-backed harness. The repaired tree awaits the operator's current
workspace timing and final gate receipts.

Scoped format and Clippy with warnings denied passed for `arc-cli`,
`arc-daemon` and `arc-desktop`. The built-daemon checks passed for
`policy_learning` (2 in 12.83 s), `policy_adaptive` (2 in 12.79 s),
`policy_fair_turn` (1 in 3.68 s), `meter_trends` (2 in 1.97 s) and
`registered_commands` (49 in 5.47 s), including the Phase 4 switch and
trend reads through the bridge. The four admission composition tests
passed, including `a_learned_estimate_under_a_window_fallback_keeps_the_fallback_evidence`,
which checks that the estimate, `fallback_reason`, `window_before` and
`window_after` survive composition. The five CLI child-supervisor tests,
all four `learning_isolation` tests and the isolated daemon
`lifecycle_tests::sigterm_reaps_stalled_handlers_and_joins_worker` passed.
The two traceability Bun files passed 29 tests and the traceability CLI
reconciled all 316 primary rows.
The repair used oma-backend, oma-debug and oma-docs. Code inspection used
scoped file reads because Serena was unavailable in the Actor session.

### Integration attempt 10 repairs

The 2026-12-04 16:19 UTC runner retained all 33 desktop traffic cases and
passed format, Clippy and the fixed Bun command (440 cases). The workspace
test command exited 101 with the fair-turn assertion failing in its second
consecutive full run. Its isolated rerun passed. The full run took
1,230.204 s against the 1,200 s limit. Duration failed. Final traceability,
per-crate coverage and the coverage-backed architecture harness were
skipped. In this attempt, the operator's offline prerequisite
`CARGO_NET_OFFLINE=true cargo fetch --locked` passed with the existing lockfile.

The fair-turn test now holds the launched Build until it checks the learned
grant, decision history and earlier queued job. It then injects Critical
pressure, observes an audited `under_prediction_critical` fallback while
the Build stays running, and confirms that the waiter and the trained
signature's next Build receive static reservations. The typed prediction
error retains the original P95 and reports `basis=learned`. Before the
repair the test reached the reservation raise but timed out waiting for
the fallback audit. Two focused runs with the repair passed in 7.99 s
and 7.36 s. Fairness records and their launch-time re-records now keep
storage-only learning attribution for the permit generation. The public
decision reason, evidence shape, schema pin and IPC remain compatible.

The same focused lane run passed `policy_learning` (2 in 12.82 s),
`policy_adaptive` (2 in 11.99 s), `meter_trends` (2 in 0.85 s), the four
admission-composition cases and all four `learning_isolation` cases. The
storage fairness case also passed and checks that re-recording preserves
both the displayed reason and the grant attribution. The QA file matches
the accepted snapshot byte for byte. The current matrix reconciles to the
counts above.

Runner durations before and after the preceding registration repair, in
seconds. These are separate runner runs and include differences in host load.

| Runner target | 2026-12-03 22:22 UTC | 2026-12-04 16:19 UTC |
| --- | ---: | ---: |
| Workspace tests | 1472.3 | 1230.204 |
| Daemon native tools | 116.99 | 86.85 |
| Desktop native tools | 138.53 | 85.49 |
| Daemon Bun | 9.69 | 9.92 |
| Desktop Bun | 66.17 | 38.38 |
| Daemon Python | 22.50 | 21.60 |
| Desktop Python | 37.17 | 29.48 |
| Managed execution | 119.04 | 111.78 |
| Traffic policy | 44.88 | 45.51 |

This attempt separates the Swift build and XCTest warmups, so a build pair
can begin when its trees are ready. The XCTest trees compile their library
and actual test target. Build trees compile the plugin and native host
tool. The ordered pairs, native executions and
registered-bridge checks retain their original test names. Compiled
inventories matched all 204 daemon and 7 desktop native-tool names, and
all 193 managed execution names. On the changed tree, 159 daemon native
cases passed in 33.26 s and 4 registered desktop cases passed in 26.54 s.
Two daemon synthetic Swift stream cases and one registered synthetic stream
case passed in 1.05 s and 0.28 s, respectively. The operator runner owns
the SwiftPM-backed runtime and combined timing.

In the pressure-audit test, a real managed Build holds the fixture on its
1-second active Meter cadence through the second Normal publication and
Warning audit. The startup Critical, repeated Critical, two distinct
Normal samples, Warning payload and restart durability assertions remain.
The exact case passed in 22.89 s before and 5.39 s after the repair. The
full `traffic_policy` target passed 13 cases in 30.22 s, and the
`registered_commands` target passed 49 in 5.42 s, including both Phase 4
bridge cases. The two Bun traceability files passed all 29 tests with
Bun 1.4.4. The traceability CLI reconciled all 316 primary rows.

Managed execution uses private endpoints and PTYs for the daemon-free
cases, which can run outside the per-user daemon lock. The native socket
inventory fixture compiles once per test process and gives every caller a
private library copy. The isolated descriptor matrix reproduced
`INVALID_REQUEST` when five live wrappers sent late registration retries
through the serialized real backend. The repair allows two concurrent
wrappers in `committed-register` and `shared-budget` and keeps all five
descriptor masks, 13 outage classes and native comparisons. The exact
matrix passed in 22.52 s, and the other 22 affected cases passed in 5.72 s.
The broader scoped `managed_exec` run passed 192 in 108.72 s, with the
historical runner case filtered from that invocation. Rust format and
scoped Clippy with warnings denied passed for the four affected crates.

The operator's read-only duration check confirmed that the 1,230.204 s
receipt predates these edits. Final workspace duration, traceability,
per-crate coverage and the coverage-backed harness await a current-input
operator receipt.

### Integration attempt 11 Critical fallback

With adaptation ON, `policy_fair_turn` trains the Test window from 1 to 2.
After the learned fair-turn Build triggers `under_prediction_critical`,
the default budget can fit two static Test reservations. Before the fix,
the second Test recorded `admit / window_grown` while the first held its
permit. The test now passes with `wait / class_window`, the Critical
fallback reason, window evidence `2 → 1` and no second permit until the
first Test exits. The running Build still exits normally after release.
Admission composition uses the static reservation and window
during Critical underprediction. A window-only regression retains the
learned reservation and its fallback evidence. The schema, IPC and reason
projection are unchanged.

The last operator receipt, from the 2026-12-04 17:12 UTC integration run,
passed format, Clippy, 4,419 Rust tests in 143 binaries and 440 Bun tests.
The workspace run took 1,188.426 s against the 1,200 s limit. Traceability,
coverage for all 11 crates (88.61%–99.66%), and the coverage-backed harness
also passed. The receipt predates the Critical fallback repair. Its test
inventories retain all daemon names and all 33 desktop bridge cases, with
127 duplicate desktop registrations removed per target. The four Python
ordering cases still exercise both read paths.

The durations below come from separate runner runs.

| Runner target | 2026-12-03 22:22 UTC | 2026-12-04 17:12 UTC |
| --- | ---: | ---: |
| Workspace tests | 1,472.3 s | 1,188.426 s |
| Daemon native tools | 116.99 s | 67.58 s |
| Desktop native tools | 138.53 s | 59.05 s |
| Daemon Bun | 9.69 s | 10.19 s |
| Desktop Bun | 66.17 s | 29.03 s |
| Daemon Python | 22.50 s | 21.11 s |
| Desktop Python | 37.17 s | 19.86 s |

These receipts are historical. The test-stability cycle's measurements are
recorded in the [test-stability outcome](#test-stability-integration-outcome).

The locked offline Cargo preflight and daemon/CLI build passed in this
workspace. The extended `policy_fair_turn` passed in 12.68 s and 11.37 s.
The same targeted run passed `policy_adaptive` (2 in 12.03 s),
`policy_learning` (2 in 12.95 s) and `meter_trends` (2 in 0.80 s).
The four storage composition tests passed, including the assertion that a
window-only swap regression retains the learned reservation, fallback
reason and window values. The isolated daemon SIGTERM lifecycle test,
format check, scoped Clippy for `arc-storage` and `arc-cli`, and 29 Bun
traceability tests passed. The repair used oma-backend, oma-debug and
oma-docs. Code inspection used the paths supplied by the review because
Serena tools were unavailable in the Actor session. The attempt 11 source
awaits an operator receipt for the final gates.

### Integration attempt 13 static fallback and per-signature scheduling

Attempt 13 worked on snapshot `be31db4b4176b7cdaed28963b988e4cb02d01ae3`
(tree `e8efee6113bf2e6c9a4d5ff72bf8867581361421`). Its edits are
uncommitted on that snapshot and are not in the accepted baseline. It
carries the archived final review's findings to closure with fresh
evidence. Row statuses and the counts above are unchanged, and
`scripts/requirements/traceability.ts` still reconciles all 316 rows.

- Operator patches applied: `nested-governor-launch-lineage-fixed.patch`
  (29 daemon Governor and lineage cases passed, including
  `launch_lineage::governor_launch_refreshes_a_stale_native_lineage_after_root_attachment`;
  one needless borrow was removed for Clippy) and
  `phase4-lane-a-shared-off-integration.patch` (all 7
  `learning_stats::terminal` cases passed, including the tree-first OFF
  case through `complete_tree`).
- POL-007 / §11.6 (d): a failure-rate or swap regression now restores the
  static reservation and window. The grant records `fallback_l0` with the
  exact reason and the rejected estimate, and Critical underprediction
  takes precedence. This supersedes attempt 11's window-only retention.
  `CHECK_FULL_L0_GRANTS` is now `true` in `policy_adaptive/rate.rs`, and
  its static-grant assertions pass.
- Budget waits under a learned reservation keep that evidence.
  Fair-head and backfill selection evaluate each queued candidate under
  its own effective policy. The new contention case in `policy_fair_turn`
  failed when the polling job's policy was used for every candidate
  (`watchdog: decision admit/backfill … last: [("wait", "fifo", Null)]`)
  and passes with the fix.
- The fair Build in `policy_fair_turn` is spawned held and is released only
  after the permit, RUNNING, decision-history and Critical-fallback
  assertions, so `policy-fair-turn-retain-grant.patch` needs no successor.
- Standalone durations on this host: `policy_adaptive` 2 in 13.78 s,
  `policy_learning` 2 in 12.50 s, `policy_fair_turn` 1 in 9.07 s and 11.37 s
  (11.32 s before the new case), `meter_trends` 4 in 1.07 s, and the three
  `registered_commands` Phase 4 cases in 2.30 s.
- Inventories (`--list`) are unchanged: daemon `traffic_native_tools` 204,
  `traffic_bun_scripts` 134 and `traffic_python_tests` 153; desktop 7, 20
  and 6. Zero tests are ignored. The 33 desktop cases call the registered
  Router, so they are not semantic duplicates, and no further
  deduplication was made. No timing saving is claimed.
- Flaky rule: the attempt 11 receipt (1,233.869 s) failed only
  `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`
  at its 60 s watchdog. It passed alone, and the preceding receipt passed
  in 1,188.426 s. Lifecycle, the Cursor hook, `managed_exec` group-stop,
  vault reconciliation and the `meter.test.ts` stale-readings case each
  failed in an earlier full run. The Cursor hook and the stale-readings
  case passed alone. The isolated reruns of group-stop and vault
  reconciliation were skipped, so the runner must recheck those two. No
  available receipt shows any of them failing in two consecutive checks or
  alone. All are recorded and none was changed.

## phase-3-closeout integration outcome

Cycle `phase-3-closeout` closes the six Phase 3 rows that still had a HOST
item this host can prove: the cross-vendor owner merge and lease
reconciliation (Lane A), ARC-created container artifacts (Lane B), and the
Sweeper switch panel with daemon-acknowledged rollback plus the aggregate
safety suite (Lane C). Accepted baseline
`3d883c7063ead41d7d8ece4cf650f329429ad9b3` (tree
`fbcfa6d5d2285dfba97454d171e7705094d123dd`). The integration task worked on
snapshot `e815e5d8a8a32697bd5fc3cf916ed45af487ade4` (tree
`9b38486bb8e5a8db4f6164f1a26d7fcca5b77c2c`), which merges the contract and
the three lane deliveries. Its own edits are uncommitted on that snapshot,
and none of it is in the accepted baseline. The
[closeout record](closing.md#phase-3-closeout) maps each HOST item to its
named production-path test. File owners, frozen interfaces, measured
durations and the Docker citations are in
[contract.md](../../.arc-verify/phase-3-closeout/contract.md).

- Complete (1): AT-GUI-03.
- Blocked (5), each with only EXTERNAL items left: SWP-024 (item 3),
  SWP-025 (item 3), NFR-008 (item 2), G-06 (item 2), NFR-021 (item 4).
- NFR-021 items 1 and 3 cite the existing `at_trf_10` and `at_swp_10`
  tests; item 2 and SWP-024 are proven on browser-profile leases (macOS).

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 66 | 1 | 0 | 41 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Phase 3's only Partial row is SAFE-006. Phase 3 still has open HOST items:
SAFE-006 item 4 and SWP-030 item 6 (a project candidate on a second mounted
filesystem, which this host's test user cannot provide), pending operator
reclassification. No phase is declared finished. No live vendor session,
real Docker Engine, real browser or second filesystem was used, and the
cycle claims no customer or revenue effect.

## phase-3-conversation-cache integration outcome

Cycle `phase-3-conversation-cache` adds Conversation GC
(`sweeper.conversations`, §12.8) and Cache/Artifact GC with Disk Pressure
prioritisation and throttling (`sweeper.cache`, `sweeper.shared_cache`,
`sweeper.disk_pressure`, §12.10-§12.11), and hardens the shared GC safety
path. Accepted baseline `e252b1bd30c47afb3b416f10048c3f49570c4759` (tree
`0afbce837a44e503660797932efc0f06a334657f`). Integration attempt 1 worked on
snapshot `294123da96e3d8404d7e77a2345b351d13816841` (tree
`595571eec8b6880caad85150dc4bdeadabd048e3`); attempt 2 inspected snapshot
`331f55083982162aaa97ebf38612d5dca4cb3ecd` (tree
`b4d1be04b079505be75351a17900e9d9b21d2e1d`), which adds attempt 1's edits,
the Lane B repair and `.arc-verify/phase-3-conversation-cache/qa.md`.
Attempt 2's own edits are uncommitted on it, and none of it is in the
accepted baseline. QA's four blockers (B1 SWP-019 priority, B2 MET-030
item 1, B3 the Traffic test peer, B4 SWP-001 item 1) are each resolved in
that snapshot, as the
[closing record](closing.md#phase-3-conversation-and-cache) lists. The
[conversation and cache record](closing.md#phase-3-conversation-and-cache)
maps each HOST item to its named production-path test: built `arcctl`, a
real daemon, a temporary HOME, the installed Claude Code hook with fixture
transcripts, fixture builds, an offline browser stub and Docker stub, and
fixture `git` executables.

- Complete (18): AT-SWP-12, SAFE-015, DEC-018, MET-023, ADR-009, SWP-015, SWP-023, R-012, SAFE-010, SAFE-012, NFR-026, ADR-008, MET-030, MET-019, SWP-020, SWP-013, DEC-015, MTR-010.
- Blocked (11), each with only EXTERNAL items left: SWP-014, AT-SWP-08, R-010, SAFE-009, NFR-013, SWP-016, SWP-019, R-020, SWP-001, MTR-012, G-05.
- SAFE-010 and ADR-008 item 1 rest on the Worktree delete, the only kind
  that runs the full `safety::validate` path; the other kinds record a
  per-attempt revalidation on their existing checks.
- Conversation GC reaches a record only through macOS volfs
  (`/.vol/<device>/<inode>`); on a volume without it nothing is claimed or
  deleted.
- Switch rows set Complete: `sweeper.enabled`, `processes`, `browsers`,
  `conversations`, `worktrees`, `cache`, `shared_cache`, `disk_pressure`
  and `scan_only`.

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 65 | 2 | 5 | 36 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Phase 3's remaining Partial rows are SAFE-006 (item 4, a second filesystem)
and NFR-021; its 5 Pending rows were not selected. The runner owns the four
verification commands, per-crate coverage, traceability, the 500-line
limit, desktop and SwiftPM checks and the 1,200-second workspace budget;
its passing check on the final input is the execution receipt. No phase is
declared finished. No live vendor session, real browser, real cache or
second filesystem was used, and the cycle claims no customer or revenue
effect.

## phase-3-owned-resources integration outcome

Cycle `phase-3-owned-resources` adds three ownership-proven Sweeper kinds:
the Worktree Janitor (`sweeper.worktrees`, §12.9), the Agent-Owned Browser
Reaper (`sweeper.browsers`, §12.7) and the orphan Process Reaper as the
`sweeper.processes` kind (§12.6). Accepted baseline `9d74a3e969738a96eedc98acbd7205984544395f` (tree
`be7760ff18d2179fc71f5602c5a7f0006054361e`). Integration attempt 1 worked on
snapshot `8f3ce5ee2030bc33cefbd92d18593396775fceec` (tree
`76f477f31b79732b6938aa132f6e03c749d1fb58`), which merges the contract and
the three lane deliveries. Attempt 2 works on snapshot
`2f5d7c03e1a9706feac7f894e64b1d7cac0486f3` (tree
`42d9d212f6951f5220fd64cadfa4993b2f6dc0b5`). Attempt 3 works on snapshot
`13e8aa0138caa00739f5c9c01f6892c6d6939c70` (tree
`fba9b05155196a68d61382c7478968df077de23f`), which carries attempt 2's
edits; attempt 3's own edits are uncommitted on it. None of it is in the
accepted baseline. The delivered `qa.md` reviewed commit `b114e12e` (tree
`42d9d212`), after attempt 1 and before attempt 2. It names Q1, Q2 and Q4 as
blocking and Q3 as already resolved. Attempt 2 repairs Q1 (the process
kind's SIGKILL gate) and Q2 (adding `sweep_processes`
`at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm`),
which resolves Q4. It also strengthens the Lane B and C identity assertions.
Attempt 3 repairs a nondeterministic watchdog in `traffic_native_tools` and
changes no row status. Attempt 4 repairs the Go direct fixture's stdin race
(`BrokenPipe` from a build that exits unread). It also makes the governor
Go environment comparison name each differing variable and keep the direct
record. That comparison failed in both goal-verification runs and could not
be reproduced. No row status changes.
The [owned-resources
record](closing.md#phase-3-owned-resources) maps each HOST item to its named
production-path test: built `arcctl`, a real daemon, a temporary HOME,
fixture Git repositories, an offline browser stub and a fixture agent.

- Complete (30): SWP-009, SWP-010, SWP-011, SAFE-004, SAFE-005, AT-SWP-05, AT-SWP-06, AT-SWP-07, AT-SWP-09, DEC-016, ADR-007, R-009, MET-021, MET-011, SWP-022, AT-SWP-13, DEC-017, R-008, MET-012, MET-022, AT-SWP-10, SAFE-014, SWP-004, DEC-019, SWP-012, R-011, NFR-025, SWP-017, AT-SWP-11, NFR-015.
- Blocked (15), each with only EXTERNAL items left: SWP-007, SWP-008, SWP-021, AT-SWP-03, AT-SWP-04, SAFE-003, SWP-018, SWP-002, SWP-003, SWP-005, SWP-006, AT-SWP-01, AT-SWP-02, AT-SWP-14, SAFE-002.
- Partial (1): SAFE-006. Items 1-3 pass. Item 4 has a test for its symlink
  half only; a project candidate on another filesystem has no
  production-path test on this host. Remaining: item 4.

Counts recomputed from the rows by `scripts/requirements/traceability.ts`:

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 47 | 3 | 33 | 25 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Phase 3 is 47/3/33/25 rather than 48/2/33/25, because SAFE-006 keeps
Partial. The runner owns the four verification commands, per-crate coverage,
traceability, the 500-line limit, desktop and SwiftPM checks and the
1,200-second workspace budget; its passing check on the final input is the
execution receipt. Independent QA reports in
`.arc-verify/phase-3-owned-resources/qa.md`. No phase is declared finished.
No real browser, vendor session or second filesystem was used, and the
cycle claims no customer or revenue effect.

## Phase 3 headless Sweeper integration outcome

Cycle `phase-3-headless-sweeper` makes the Sweeper usable and verifiable
through `arcctl` without the desktop: `sweep scan`, the SRS form
`sweep run --scan-only`, a bounded `sweep inventory` read, global OFF at
every destructive start, and `gc.process.terminated` through
`sweep metrics --json`. Accepted baseline
`e9f3fd5e54b78e640aeaee8d6c579cec8c9be8be` (tree
`b8890be15bfcbd4aa38e5838248247e3337d5e6d`); integration attempt 1 worked on
snapshot `4cc85f0f9664f93d2c466a3376fd0c92c51c64c5` (tree
`23d5613cf9c534ef3ee7d2b6aa02eb9716b325a3`), which merges the contract and
the three lanes and is not in the accepted baseline. The
[headless Sweeper record](closing.md#phase-3-headless-sweeper) maps each HOST
item to its named production-path test.

- Complete (3 new): SAFE-013 —
  `arc-daemon --test sweep_global_off` `global_off_blocks_project_and_docker_starts`
  and `arc-daemon --test managed_exec`
  `reaper_global_off::global_off_blocks_reaper_signals_and_pending_escalation`;
  MET-018 — `arc-cli --test sweep_headless`
  `journey::headless_sweeper_journey_and_candidate_count`; MET-020 —
  `arc-daemon --test managed_exec`
  `reaper_metric::confirmed_orphan_termination_metric_survives_restart`.
- Blocked (1 new): NFR-018 — items 1-2 keep the accepted Governor evidence,
  item 3 is `journey::headless_sweeper_journey_and_candidate_count`; only
  EXTERNAL item 4 (headless operation on Windows/WSL) remains.
- Every other row keeps its status. Phase 3 keeps 4 Partial rows (SAFE-002,
  NFR-021, DEC-019, ADR-008).

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 17 | 4 | 77 | 10 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

The runner owns the four verification commands, per-crate coverage,
traceability, the 500-line limit, desktop and SwiftPM checks and the
1,200-second workspace budget; its passing check on the final input is the
execution receipt. Independent QA reports in
`.arc-verify/phase-3-headless-sweeper/qa.md`. No phase is declared finished.
No live Docker Engine, vendor session or telemetry service was used, and the
cycle claims no customer or revenue effect.

## Phase 3 project, Docker and telemetry sweep integration outcome

Cycle `phase-3-sweep-foundation` opens Phase 3 with User-Scoped Project Sweep
(§12.14), Local Docker Sweep (§12.15) and Anonymous Usage Statistics
(§17.5). The [closing lists](closing.md#phase-3-project-docker-and-telemetry-sweep)
are derived from the cited SRS lines and mark every item HOST or EXTERNAL.
Each HOST item names a passing production-path test: built `arcctl` or the
registered Tauri handler, then a real daemon, in a temporary HOME. The tests
use fixture Git repositories, an offline docker stub, or a loopback HTTPS
receiver with a fixture CA. Accepted baseline `1d578abf3fe7dcc50d7ebaefd66a1ee378e5b567`
(tree `154ac9f6a37f7e7527d9631feaeb1061e25e3ae3`). Integration attempt 1
worked on snapshot `2193063514eca41fa8059f846049d6ddb027dbc7` (tree
`7d861b5a2d692f76debffb6f4c3553678b4f08e4`). Attempt 2 worked on snapshot
`8a94a90751c8c5fb79b3aaa0202639fde211df43` (tree
`fc9aa974e931e36fb1ffe9d06b8340b37c6ea940`) and added independent QA's G4
(low-priority pass), W3 (content-read test) and SWP-031 venv notes. Attempt 3
worked on snapshot `94a5c5584b499a525824307732372f8575e7a42d` (tree
`f56be62690e37332331ec97ce3bca0a8c79c1cc4`), which carries both. It moved
AT-SWP-17 into `sweep_project_more` to keep both binaries under 15 s, and it
re-ran the SWP-030 item 6 probe. The final-review repair (contract task,
attempt 3) made Docker volumes anonymous only on the engine's label, kept a
local database inside a stale catalogue tree, gated and raced every
telemetry socket write against OFF, and added the Compose volume case; row
statuses and counts are unchanged. None of this is in the accepted
baseline.

- Complete (14): SWP-027, SWP-028, SWP-029, SWP-031, SWP-035, AT-SWP-15,
  AT-SWP-16, AT-SWP-17, AT-SWP-18, AT-SWP-20, AT-SWP-21, DEC-025, ADR-015,
  ADR-016; plus the toggle rows `sweeper.project_roots`,
  `sweeper.build_artifacts`, `sweeper.dependency_dirs`, `sweeper.docker`,
  `sweeper.docker_named_volumes` and `telemetry.enabled`.
- Blocked (9), every HOST item passing and only named EXTERNAL items
  remaining: SWP-026 (Windows paths), SWP-030 (a second filesystem this host
  refuses to create), SWP-032, SWP-033, SWP-034, AT-SWP-19 and DEC-026 (real
  Docker Engine; Windows endpoints), DEC-027 and ADR-017 (live Aptabase
  service; provisioning).
- The other 85 Phase 3 rows have finite lists under
  [Other Phase 3 rows](closing.md#other-phase-3-rows). This cycle names no
  new test for them, so 5 stay Partial and 80 stay Pending.

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 14 | 5 | 80 | 9 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

The §22 Phase 3 DoD claims in scope each cite a test that fails if the claim
breaks. No deletion in an unregistered folder, and none of a gitignored file
outside the catalogue: `arc-cli --test sweep_project`
`scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`.
No deletion of a named volume while its switch is OFF: `arc-cli --test
sweep_docker`
`volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`.
A reclaimed amount and an audit record for every delete: the same tests and
`targets::at_swp_19_images_containers_exclusions_and_build_cache`. The DoD
clauses for browsers, worktrees, active sessions and AT-SWP-01..14 belong to
rows outside this selection and are not claimed. No phase is declared
finished. Nothing was sent to a real telemetry service. The cycle claims no
customer or revenue effect.

## Phase 1 event-audit integration outcome

ADR-003: Complete

The [closing assessment](closing.md#phase-1-event-audit-integration) records
the accepted baseline `bdb06de85b7f8ada4ea86d287649a122f419226c` (tree
`93230a63f4e900d42e23b941da2ff9af4830ac77`) and the integration snapshot
`a7a64e936897a44710a618321f1ed5ce5f7ef8b6` (tree
`c651d67018fc8a77d38a35034e74a3a41027668a`). It maps each of the 19 SRS
§19.1 classes to a named production-path test that the runner passed. It also
records the restart and transaction-consistency tests and the scope limits.
ADR-003 moves Partial → Complete. Every other row keeps its status, including
POL-003 and MET-007, which stay Partial. The runner owns this delivery's
workspace, Bun, coverage, traceability, architecture and duration gates.
Independent QA is reported separately in
`.arc-verify/phase-1-event-audit/qa.md`.

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 67 | 2 | 0 | 2 |
| Phase 2 | 43 | 32 | 1 | 0 | 10 |
| Phase 3 | 108 | 14 | 5 | 80 | 9 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Cycle `phase-2-detector-catalogue-2026-11-26` opens Phase 2 with the Detector
tool-family catalogue. DET-003 and DEC-011 move Partial → Complete; DET-010
and DET-013 move Pending/Outstanding → Complete; DET-015 moves
Pending/Unverified → Complete. Phase 2 moves from 4 Complete, 8 Partial, 30
Pending and 1 Blocked to 9, 6, 27 and 1 of 43. Phase 0 (22, 1, 0, 17 of 40)
and Phase 1 (67, 2, 0, 2 of 71) are unchanged. The evidence is the
[Phase 2 detector catalogue](closing.md#phase-2-detector-catalogue) closing
lists and their [integration record](closing.md#phase-2-detector-catalogue-integration):
the DET-015 corpus measures 0 / 111 fixture-scope misclassifications and 0 / 6
remote CI or remote execution cases classified local. Independent QA is
reported separately in `.arc-verify/phase-2-detector-catalogue/qa.md`.

Cycle `phase-2-vendor-catalogue-2026-11-26` starts the Phase 2 vendor
programme and closes the Watch/Dev Server lease. VND-001, VND-004, VND-006,
TRF-019, AT-PLG-04 and R-006 move from Pending/Outstanding to Complete. Phase
2 moves from 9 Complete, 6 Partial, 27 Pending and 1 Blocked to 15, 6, 21 and
1 of 43. Phase 0 (22, 1, 0, 17 of 40) and Phase 1 (67, 2, 0, 2 of 71) are
unchanged. The evidence is the
[Phase 2 vendor catalogue and long leases](closing.md#phase-2-vendor-catalogue-and-long-leases)
closing lists, together with their
[integration record](closing.md#phase-2-vendor-catalogue-integration). That
section also gives finite closing lists for the other Phase 2 rows, none of
which changes status. Independent QA is reported separately in
`.arc-verify/phase-2-vendor-catalogue/qa.md`.

Cycle `phase-2-vendor-lifecycle` closes eight vendor-lifecycle rows for each
vendor ARC installs into (Claude Code, Codex and Cursor). VND-007, VND-008,
VND-012, VND-014 and VND-015 move Pending → Complete, AT-PLG-03 moves
Partial → Complete, and VND-010 and VND-011 move Pending → Blocked, with only
their EXTERNAL item 2 remaining. Phase 2 moves from 15 Complete, 6 Partial,
21 Pending and 1 Blocked to 21, 5, 14 and 3 of 43. Phase 0 (22, 1, 0, 17 of
40) and Phase 1 (67, 2, 0, 2 of 71) are unchanged. G-03, ADR-006 and R-001
keep their status. The evidence is the named tests in the
[Other Phase 2 rows](closing.md#other-phase-2-rows) closing lists and their
[integration record](closing.md#phase-2-vendor-lifecycle-integration). The
cycle claims no customer or revenue effect. Independent QA is reported
separately in `.arc-verify/phase-2-vendor-lifecycle/qa.md`.

Cycle `phase-2-fallback-trust` closes the fallback grades, the Codex public
package separation and plugin trust. ADR-006, ADR-013 and R-001 (Catalogs)
move Pending/Outstanding → Complete, R-016 (Catalogs) moves Partial →
Complete, and AT-PLG-02 (Acceptance) and R-002 (Catalogs) move
Pending/Outstanding → Blocked, with only their EXTERNAL item remaining.
Phase 2 moves from 21 Complete, 5 Partial, 14 Pending and 3 Blocked to 25 Complete, 4 Partial, 9 Pending and 5 Blocked of 43.
Phase 0 (22, 1, 0, 17 of 40) and Phase 1 (67, 2, 0, 2 of 71) are unchanged.
The evidence is the named tests in the
[Other Phase 2 rows](closing.md#other-phase-2-rows) closing lists and their
[integration record](closing.md#phase-2-fallback-grades-and-plugin-trust-integration),
under the contract `.arc-verify/phase-2-fallback-trust/contract.md`. The
cycle claims no customer or revenue effect. Independent QA is reported
separately in `.arc-verify/phase-2-fallback-trust/qa.md`.

Cycle `phase-2-vendor-adapters` adds ARC adapters for the eight vendors that
had none (Antigravity, Grok Build, Kiro, Qwen Code, DeepSeek Harness, Pi,
Command Code and OpenCode) behind one adapter registry. VND-002 and VND-005
move Partial → Complete, AT-PLG-01, DEC-002 and G-03 move
Pending/Outstanding → Complete, ADR-001 moves Partial → Complete, DEC-021
moves Pending/Outstanding → Blocked and DEC-024 Partial → Blocked, each with
only its EXTERNAL item remaining. VND-009 moves Pending/Outstanding →
Partial: Kiro documents no tool-call id, so items 1-2 remain for Kiro. Phase 2
moves from 25 Complete, 4 Partial, 9 Pending and 5 Blocked to 31 Complete,
1 Partial, 4 Pending and 7 Blocked of 43.
Phase 0 (22, 1, 0, 17 of 40) and Phase 1 (67, 2, 0, 2 of 71) are unchanged.
The new adapters declare no tested
host range, so each resolves to Observe with its reason, never Rewrite or
Managed. The evidence is the named tests in the
[Other Phase 2 rows](closing.md#other-phase-2-rows) closing lists and their
[integration record](closing.md#phase-2-vendor-adapters-integration), under
the contract `.arc-verify/phase-2-vendor-adapters/contract.md`. The cycle
claims no customer or revenue effect. Independent QA is reported separately
in `.arc-verify/phase-2-vendor-adapters/qa.md`.

Cycle `phase-2-packages-sdk` adds native packages, a verified package update
and the community plugin SDK. VND-017 moves Pending/Outstanding → Complete;
VND-003 and VND-016 move Pending/Outstanding → Blocked, with only their
EXTERNAL item 3 or 2 remaining; VND-013 moves Pending/Outstanding → Blocked
under rule B, because its only item is EXTERNAL. Phase 2 moves from 31
Complete, 1 Partial, 4 Pending and 7 Blocked to 32 Complete, 1 Partial,
0 Pending and 10 Blocked of 43. Phase 0 (22, 1, 0, 17 of 40) and Phase 1
(67, 2, 0, 2 of 71) are unchanged; the table above is the current state.
VND-009 stays Partial, items 1-2 remaining for Kiro. No descriptor rises
above `contract-test`, and AT-PLG-02 and ADR-013 are unchanged: the Codex
public package still holds no local hook. The evidence is the named tests
in the [Other Phase 2 rows](closing.md#other-phase-2-rows) closing lists and
their [integration record](closing.md#phase-2-packages-and-sdk-integration),
under the contract `.arc-verify/phase-2-packages-sdk/contract.md`. Nothing
was published or submitted, and the cycle claims no customer or revenue
effect. Independent QA is reported separately in
`.arc-verify/phase-2-packages-sdk/qa.md`.

The fairness and savings table below records the previous state, 66 Complete
and 3 Partial in Phase 1.

## Phase 1 fairness and savings integration outcome

The [current closing assessment](closing.md#cycle-38-recovery-current-check)
records the operator's mixed-attribution ruling, the nine out-of-scope test
removals, and the supported runner's post-ruling passes for all six named
Traffic, vendor and savings item tests. The same runner passed the mixed-queue
and unknown-signal controls, registered bridge and relevant dashboard cases,
and all three native-attribution tests. TRF-013 and DEC-010 are Complete.
An earlier Actor's fixture-lock failures are historical. The runner's full
Rust and Bun runs each failed one unrelated test that passed in its isolated
target rerun; the harness then rejected the coverage receipt. Those outcomes
are historical and detailed in the closing assessment. A later runner check
passed the four unchanged contract commands, coverage and the architecture
harness on its tested input; its workspace run took 798.5 s, within the
1,200-second budget. This Actor's new fixture-lock failures are recorded in
the closing assessment. The runner must validate this subsequent delivery with
the same commands and coverage, traceability, architecture and duration gates.
The independent QA report remains scoped to its earlier snapshot; a reviewer
must verify the five repaired delivery paths in the integrated Git index.

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 66 | 3 | 0 | 2 |
| Phase 2 | 43 | 4 | 8 | 30 | 1 |
| Phase 3 | 108 | 14 | 5 | 80 | 9 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

## Phase 1 hook, disk and writer integration outcome

The earlier [closing assessment](closing.md#phase-1-hook-disk-and-writer-integration)
records the accepted baseline, integration snapshot, named passing tests and
fixture limits. AT-TRF-01, MTR-001 and R-014 move Partial → Complete. ADR-003
remains Partial for audit item 2. At that stage Phase 1 was 64 Complete,
5 Partial, 0 Pending and 2 Blocked of 71. The independent QA report and final runner-owned gates are
separate deliveries. Later runner receipts passed the required checks and
coverage; the [closing assessment](closing.md#verification-retry-cmake-queue-notice)
records the nondeterministic final-verification retry and the correction to the
frozen QA report. Independent acceptance of the combined evidence must be
recorded in the mission review. The runner must assess these later record edits
as part of the delivery.

## Phase 1 attribution integration outcome

Accepted baseline `6f63a3a` (tree `a679952f`); the lane deliveries and integration edits are in the mission worktree. Skills used: `oma-backend`, `oma-db` and `oma-debug`. The independently written [QA snapshot](../../.arc-verify/phase-1-attribution/qa.md) is retained unchanged. The focused production-path tests and runner-owned gates are described below and in the [closing list](closing.md#remaining-phase-1-inventories).

| Selected ID | Outcome |
| --- | --- |
| MTR-007 | Complete |
| AT-MTR-03 | Complete |
| MET-027 | Complete |
| NFR-012 | Complete |
| R-005 | Complete |
| AT-MTR-02 | Complete |
| MTR-015 | Complete |
| G-01 | Complete |
| DET-009 | Complete |
| DET-014 | Complete |

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 61 | 8 | 0 | 2 |
| Phase 2 | 43 | 4 | 8 | 30 | 1 |
| Phase 3 | 108 | 14 | 5 | 80 | 9 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

Attempt 15 repaired the ordinary cache-reuse evidence. The built `arcctl classify --json` sends an opt-in observation through a separate inherited Unix datagram socket for each fixture invocation. The observation contains only the executed result branch and its four classification fields. The target asserts a computed BUILD on the first invocation, a directly observed recorded-result BUILD on the second, a computed TEST after the manifest edit, and a directly observed recorded-result TEST on the next. Each observation is compared with that same invocation's ordinary output; ordinary stderr is empty, classification runs no fixture script, and diagnostic classification and `exec` agree with the corresponding results. Missing observations fail. As a mutation check, temporarily bypassing the recorded-result branch for this fixture failed the second-invocation assertion with `computed` versus `recorded`; the bypass was removed before the passing run.

On the repaired source, `CARGO_NET_OFFLINE=true cargo test -p arc-daemon --test detector_workspace -- --nocapture` passed 2 tests in **6.78 s** and reported the non-UTF-8 classify/exec comparison VERIFIED. The unchanged `cargo test -p arc-detector --test script_resolution` passed 12 tests; `cargo test -p arc-daemon --test phase0_targets nfr_005_cached_ordinary_classification_p95_within_50_ms` passed. `cargo test -p arc-daemon --test process_attribution -- --nocapture` passed 3 tests in **35.57 s**, logging same-PID replacement across consecutive scans and no observed real zero-total interval. `cargo test -p arc-daemon --test meter_quality -- --nocapture` passed 2 tests in **29.96 s**. The existing `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` passed in 6.65 s, and `cargo test -p arc-storage --lib attribution::tests::a_zero_total_and_skipped_processes_are_flagged` passed the deterministic zero-denominator case. All commands used `CARGO_NET_OFFLINE=true`. Scoped Clippy passed with warnings denied for `arc-cli --bin arcctl` and the daemon `detector_workspace` target; targeted rustfmt and `git diff --check` passed. A direct count of the 316 unique primary inventory rows gives the phase counts above. The selected row statuses reflect the production-path evidence; runner-owned gates on this changed snapshot remain unverified.

The pre-repair runner receipt for `cargo test --workspace --no-fail-fast` passed in **1,012.468 s** on 2026-11-23, with matching input hash `d7265df0ca476b031c639b7ecb8058a239e7e31f2e0d99ed34a0d6ed2427a6fe`. The associated traceability receipt passed, and the coverage-gated harness passed using coverage receipt `2026-11-23T15-31-38-573Z-f1accf62-5cf7-4d13-8638-859765001064`; all 11 crates exceeded 80%. The workspace log recorded NFR-001 and the NFR-002 host test passing. These receipts precede the cache-observation repair and do not establish the current-tree gates. The runner must rerun the unchanged four-command contract, NFR-001, NFR-002, the workspace duration gate, traceability, per-crate coverage, and the coverage-gated architecture harness.

Before this recovery the focused production-path checks passed: `process_attribution` 3 tests in 35.67 s, `meter_quality` 2 tests in 29.93 s, and `detector_workspace` 2 tests in 6.46 s. The unchanged `script_resolution` passed 12 tests, NFR-005 passed, and `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job` passed in 6.65 s. The attribution run logged a same-PID replacement across consecutive native scans; no real zero-total interval was observed. The arc-storage test `attribution::tests::a_zero_total_and_skipped_processes_are_flagged` passed separately for a zero denominator. The detector run reported the non-UTF-8 classify/exec comparison as VERIFIED. The Meter target also exercises the old-peer v1 request, response and CLI byte comparisons, successful job-specific privacy diagnostics, and classified queued/granted BUILD footprint. Earlier focused checks passed `meter_readings`, `agent_test_journey`, `hook_event_identity`, `project_fairness` and the Traffic storage suite.

Final-review repair: the named detector test reads the daemon's separately negotiated, job-scoped local workspace compound and verifies the TEST and BUILD members' own localities and the UNKNOWN/OBSERVE admission without a Traffic reservation; legacy four-field output remains the projection. It also uses the built CLI against a peer that rejects the capability and checks that peer received only the probe, not member details. The same target proves cache misses, hits and edit invalidation with an `ARC_DB_PATH` under `/tmp` and with `TMPDIR` covering the usual state directory. In the latter case the bounded cache is in daemon memory. The IPC unit checks cover the legacy projection and malformed compounds; 30 focused CLI metadata tests, 18 classification tests and a CLI old-peer unit test passed. Scoped Clippy passed with warnings denied for the IPC library, CLI binary and tests, daemon binary and detector test target. The runner must recheck all integrated gates on this changed tree.

The first memory-cache attempt missed on its second read; carrying the bounded entry as a serialized JSON string repaired the repeat-read path. A later detector run failed because the fixture peer inherited a nonblocking accepted socket; explicitly making that socket blocking repaired the fixture, and the target passed afterward. One intervening fixture build failed because its separately compiled execution module lacked the new module registration; the registration was added and subsequent focused checks passed.

Serena tools were unavailable in this session; source navigation used targeted local searches and scoped reads. The detector target's new assertions were moved into existing-target helper modules to keep its root file below 500 lines.

Earlier focused commands, each with `CARGO_NET_OFFLINE=true`:

- `cargo test -p arc-detector --test script_resolution`
- `cargo test -p arc-daemon --test detector_workspace -- --nocapture`
- `cargo test -p arc-daemon --test meter_quality -- --nocapture`
- `cargo test -p arc-daemon --test process_attribution -- --nocapture`
- `cargo test -p arc-daemon --test phase0_targets nfr_005_cached_ordinary_classification_p95_within_50_ms`
- `cargo test -p arc-daemon --test job_process_meter mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`
- `cargo test -p arc-storage --lib attribution::tests::a_zero_total_and_skipped_processes_are_flagged`

An initial attempt at the last test used `-p arc-meter` and matched zero tests; the arc-storage command above matched and passed the intended test. `git diff --check` passed for this report.

Recovery now binds a missing end footprint to `unavailable` in the same SQLite transaction that abandons the recovered job and releases its permit. A late authenticated completion cannot replace that state; a previously stored reading wins. The Meter target captures the original observer's directory, kills that observer while its end walk is held, observes the original permit released and a successor mutate the directory, then observes the late walk measure the changed allocation, lets the late completion commit and verifies the original end remains unavailable. A storage regression checks rollback of both release and binding on a forced write failure, active-job preservation and restart. The ordinary overlapping grant, completion and deadline cases remain in the named target.

The native CPU-gap fixture requires the old false-complete condition instead of accepting a partial legacy tree. One run observed a 26,066 μs unwaited burner absent from every sample, a complete legacy tree, 0.023757 s waited CPU and 0.076721873 s sampled root CPU; the negotiated individual total and unwaited CPU and the project aggregate were partial. The root does not wait for the burner, which is automatically reaped. The deterministic projection and aggregation checks remain as complementary evidence.

An earlier runner invocation of `cargo test --workspace --no-fail-fast` exited successfully on 2026-11-23, but its 1,411.5 s wall time exceeded the 1,200 s gate. Its binary report attributed 883.3 s to 109 reported test binaries and left 528.2 s outside their reported durations; Cargo reported 1.11 s of test-profile preparation. The source-input hashes before and after that invocation matched. Its log recorded the three named production-path tests, the existing G-01 test, NFR-001 and NFR-005 passing; it measured `process_attribution` at 34.68 s, `meter_quality` at 30.74 s and `detector_workspace` at 6.67 s. This is historical evidence; the fresh post-prewarm run is reported below.

Earlier focused profiling measured first launches of newly linked `arc-storage` test binaries at about 2.5 s each and saw `cargo test -p arc-storage` take 37.4 s initially versus 15.4 s on repeat, with about 14 s reported inside tests on both runs. The operator's later measurement found 214.7 s to start 100 built test binaries once with `--list` and 0.01 s on repetition. Cold starts are therefore a supported explanation for part of the unclassified remainder, not a measured allocation of all 528.2 s. An earlier focused comparison found that optimizing third-party dependencies improved the selected `managed_exec` test body, and the existing `[profile.dev.package."*"] opt-level = 2` setting remains in place; workspace crates retain their debug settings. One earlier `process_attribution` run took 134.30 s under heavy host load, so the target's runtime remains load-sensitive.

After that receipt, the operator changed the integration runner to prewarm built test binaries and stop identified leftover journey fixtures before remeasuring the unchanged test inputs. The check logged at 2026-11-23T12:22:59Z built 100 test binaries in 0.8 s and started each once with `--list` in 221.1 s, but reused the earlier 1,411.5 s receipt. The runner was then revised to force a fresh measurement. Its 2026-11-23T12:39:11Z `cargo test --workspace --no-fail-fast` run exited 0 in **1,072.5 s**, below the 1,200 s limit. Its binary report records 897.9 s inside test binaries and 174.6 s outside their reported durations; it does not assign that remainder to a specific cause. The three new targets passed in 34.48 s (`process_attribution`), 30.20 s (`meter_quality`) and 6.42 s (`detector_workspace`). The same log records the existing G-01 test, NFR-001, the NFR-002 host test `bounded::native_probe_then_full_100000_attempt_workload`, and NFR-005 passing.

The runner's subsequent fixed Bun command passed 372 tests across 22 files. Its traceability check passed with reconciled phase counts and no missing or duplicate IDs. Coverage passed for all 11 crates, ranging from 90.68% to 100% against the 80% threshold; the architecture harness passed with `SKIP_COVERAGE` unset after validating that coverage receipt. Those workspace, traceability, coverage and harness receipts record source input hash `7d452ffeb601a48d01a6dd305c9ebe21180e1501ba826d3aa9841a639d146236` for the earlier tree. The final-review repairs changed source afterwards, so those receipts and the 1,072.5 s timing are historical evidence, not current-tree gates. The runner must supply new formatting, Clippy, workspace timing, Bun, traceability, coverage, harness and NFR-001/NFR-002 evidence. The independent QA file remains unchanged. No customer or revenue effect is claimed.

## Phase 1 meter and policy integration evidence

Accepted committed baseline: `9e293033803e9bf2763dd17fec337315c8bedc5b`,
tree `3b79428fbad10bcb6c1da4113e3b0f3989d32c82`. This integration inspected
Actor snapshot `08584cd0f1fc00925dd45ce3c36ab8bdf20bda40`, tree
`091e7058a3f61ded6350ccc04e48b6ffe72c7807`, which contains the contract seam
and the three lane deliveries (job process metering, usage summaries, Traffic
policy and retention). The integration edits (one test repair, one added
cross-lane unit test, `docs/managed-exec.md`, the cycle contract and these
documents) are uncommitted on that snapshot. The focused checks described
here are local receipts, not the runner's final verification. Independent QA
writes `.arc-verify/phase-1-meter-policy/qa.md` separately; it is not cited
here. The row table, bases and boundaries and the integration checks are in
[closing.md](closing.md#phase-1-meter-and-policy-assessment).

Row outcomes, all Phase 1. MTR-002, MTR-004, MTR-008, MTR-018, DET-012,
TRF-015, POL-001, POL-004, MET-002, MET-003, MET-004, MET-013, MET-015,
MET-017 and DEC-013 move Partial → Complete, and MTR-009, MTR-014, NFR-023,
MET-005, MET-009, MET-010 and MET-026 move Pending/Unverified → Complete, each
because every HOST case of its
[closing list](closing.md#remaining-phase-1-inventories) now names a passing
production-path test in `job_process_meter`, `usage_summary` or
`traffic_policy`: built `arcctl` or the installed hook, then `hook-exec` or
`arcctl exec`, then a real daemon or its own schedule. MTR-003 moves Partial →
Blocked: its HOST cases are tested and only EXTERNAL case 3 (other platforms)
remains. No other row changed.

Boundaries of the evidence. Process-tree values are Estimated (attribution C)
and macOS only. The hook journeys feed recorded Claude Code and Cursor
payloads to the installed hook; no live vendor session ran. Rollup and
retention use seeded batches across daemon restarts, not a long-run soak. No
learned policy value exists at this snapshot. No customer, retention or
revenue effect is claimed.

Focused checks on the merged tree, all passing after the one repair recorded
in closing.md: `cargo fmt --all -- --check`; `cargo clippy --workspace
--all-targets -- -D warnings`; `cargo test -p` for `arc-cli`, `arc-ipc`,
`arc-meter`, `arc-platform`, `arc-policy`, `arc-storage` and `arc-traffic`;
`arc-daemon` binaries and every target except the SwiftPM-backed
`traffic_native_tools`; `arc-desktop` targets except its
`traffic_native_tools`; and the traceability checker. Runner-owned workspace
tests, desktop Bun checks, per-crate coverage, the architecture harness and
the final review are not claimed here.

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 51 | 16 | 2 | 2 |
| Phase 2 | 43 | 4 | 8 | 30 | 1 |
| Phase 3 | 108 | 14 | 5 | 80 | 9 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

## Phase 1 resilience integration evidence

**Historical snapshot:** this section records the preceding Phase 1
resilience cycle. The 23 rows of the meter and policy cycle above still had
their earlier statuses at that stage, and the table at its end gives the
counts of that stage.

Accepted committed baseline: `f4dfeb2e919077188fbddba6a7bc398c7b4f1876`,
tree `a53e9006690617c8b99cbd133cc3ef8261f6db15`. This integration inspected
Actor snapshot `a179faf55da63e5c831e98f2c3cdfc5790cf0ce1`, tree
`14194e44766c9c867f28a59e0631c3fabefade50`, which contains the contract seam
and the three lane deliveries (Traffic resilience, Meter readings, hook event
identity). The integration edits (`docs/managed-exec.md`, the cycle contract
and these documents) are uncommitted on that snapshot. The focused checks
described here are local receipts, not the runner's final verification.
Independent QA writes `.arc-verify/phase-1-resilience/qa.md` separately; it is
not cited here. The numbered cases, the test mapping, the Meter tolerances and
deviations and the follow-ups are in
[closing.md](closing.md#phase-1-resilience-assessment).

Row outcomes, all Phase 1. TRF-009, NFR-009, AT-TRF-09, AT-TRF-10, ADR-014,
MET-024 and MET-025 move Partial → Complete, and MET-001, MET-006 and MET-008
move Pending/Unverified → Complete, each because every HOST case of its
[closing list](closing.md#remaining-phase-1-inventories) now names a passing
production-path test: built `arcctl` or the installed hook, then `hook-exec`
or `arcctl exec`, then a real daemon. MTR-001 names a test for case 2 and
keeps Partial with case 3 (disk pressure under a pressure workload) open. No
other row changed; R-018 and every EXTERNAL case were not selected.

Boundaries of the evidence. Cargo is an offline stub. The hook journeys feed
the recorded Claude Code 2.1.327 and Cursor preToolUse payloads to the
installed hook twice; no live vendor session or redelivery ran, and whether
keyed command text changes vendor approval prompts was not observed. The
schema-migrating restart steps a real daemon's database back one migration
and starts the current binary on it; no released older daemon binary ran.
The fault test uses four fixed seeds, not a long-run soak. The Meter figures
are Actor-measured, 5 runs, one macOS arm64 host, debug build. No customer,
retention or revenue effect is claimed.

Focused checks on the merged tree, all passing: `cargo fmt --all --
--check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo
test -p` for `arc-cli`, `arc-ipc`, `arc-storage`, `arc-meter` and
`arc-platform` (40 binaries) and for `arc-daemon` binaries and every target
except the SwiftPM-backed `traffic_native_tools` (24 binaries, 1,427 tests);
the two traceability Bun files and `scripts/harness/traffic-targets.test.ts`.
The `arc-cli` `governor` target first failed 9 tests because the per-crate
run preceded the build of the `arc-daemon` fixture binary it starts, and
passed 34 of 34 once it was built; no file changed for it. New binaries:
`traffic_resilience` 15.21 s, `meter_readings` 17.49 s, `hook_event_identity`
5.05 s. Runner-owned workspace tests, desktop checks, per-crate coverage, the
architecture harness and the final review are not claimed here.

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 29 | 32 | 9 | 1 |
| Phase 2 | 43 | 4 | 8 | 30 | 1 |
| Phase 3 | 108 | 14 | 5 | 80 | 9 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

## Phase 1 entry integration evidence

**Historical snapshot:** this section records the preceding Phase 1 entry
cycle. The ten Phase 1 rows closed in the resilience cycle above still had
their earlier statuses at that stage, and the table at its end gives the
counts of that stage.

Accepted committed baseline: `393f2a3f5fc9eec4a33c6ed1c6867dffa0a86a54`,
tree `f425c30b91ae9700a108b04b62dd5a1b7ed86c6b`. This integration inspected
Actor snapshot `f23f16a46d40edb1a42e09738004e847c2439087`, tree
`03b3c4de923eab9bb86e8855c35d5980a6181c63`, which contains the contract seam
and the three lane deliveries (performance targets, agent Test journey,
project fair queuing). The integration edits (one shared test-support repair
with its regression test, `docs/managed-exec.md`, the cycle contract and these
documents) are uncommitted on that snapshot. The focused checks described here
are local receipts, not the runner's final verification. Independent QA writes
`.arc-verify/phase-1-entry/qa.md` separately; it is not cited here. The
numbered cases, the measured values and the conditions of each test are in
[closing.md](closing.md#phase-1-entry-assessment).

Row outcomes. Phase 0: NFR-001, NFR-003, NFR-004 and NFR-005 move Pending →
Complete, each asserted at the SRS number by one named test on production
binaries. NFR-002 and R-004 move Pending → Blocked: their HOST case has a
named passing test and their one remaining case is external. DET-002 and
NFR-022 hold external cases only and move Pending → Blocked; nothing was run
or claimed for them. R-018 keeps Partial and was not selected. Phase 1:
AT-TRF-05, AT-TRF-06 and AT-TRF-08 move Partial → Complete against their
finite lists. Every other Phase 1 row received a
[closing list](closing.md#remaining-phase-1-inventories); of those, TRF-001,
TRF-006 and AT-MTR-01 move Partial → Complete and R-003 moves Partial →
Blocked on its external case, each because every HOST case has a named
passing test, and 64 rows keep their status with their open cases listed.
Rows that did not change keep their earlier evidence cell and cycle label.

Boundaries of the evidence. The performance values are from one macOS host
with a fixture workload and a debug build: measurements of one run, not
benchmarks or field results. The idle CPU window is 30 s, not a long-run
average. The NFR-003 bound is asserted against a no-op started through the
same shell as the hook; the absolute hook P95 and the difference against a
bare spawn are recorded in closing.md and are below 50 ms, without the
fivefold margin the asserted bound has. In the two journeys the installed
hook with a payload derived from the recorded Claude Code event stands for
the vendor, and Cargo, Bun and Vitest are offline stubs; no live vendor
session, vendor tool timeout or real toolchain was exercised. The fairness
test cancels 97 of the 100 queued builds after the fair grant is observed.
AT-MTR-01 rests on an `arc-desktop` test that this integration read and did
not run. The Phase 1 statuses are lower bounds: the sources could not be
searched here, so a case without an identified test counts as remaining. No
customer or revenue effect is claimed.

Focused checks on the final source, all passing: `cargo fmt --all --
--check`; `cargo clippy --all-targets -- -D warnings` for each crate under
`crates/` and for the workspace; `cargo test -p` for `arc-ipc`, `arc-policy`,
`arc-traffic`, `arc-storage`, `arc-detector`, `arc-cli` and `arc-daemon`,
every target except the SwiftPM-backed `traffic_native_tools`, 78 test
binaries and 2,294 tests with none failed or ignored; the two traceability
Bun files; and `bun scripts/requirements/traceability.ts`, which reconciles
all 316 rows. No test failed in a crate run and passed alone. The new test
binaries took 4.21 s (`agent_test_journey`), 34.85 s (`phase0_targets`) and
9.71 s (`project_fairness`); `managed_exec` took 130.46 s, as before.

Prerequisites not established from this workspace: `av.yaml` returns
`Operation not permitted`, so the configuration in effect remains unverified.
Runner-owned workspace tests, desktop checks, per-crate coverage, the
architecture harness and the final review are not claimed here.

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 22 | 1 | 0 | 17 |
| Phase 1 | 71 | 19 | 39 | 12 | 1 |
| Phase 2 | 43 | 4 | 8 | 30 | 1 |
| Phase 3 | 108 | 0 | 5 | 103 | 0 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

## Phase 0 locality and desktop integration evidence

**Historical snapshot:** this section records the preceding Phase 0 locality
and desktop cycle. The eight Phase 0 rows and seven Phase 1 rows assessed in
the Phase 1 entry cycle above still had their earlier statuses at that stage,
and the table at its end gives the counts of that stage.

Accepted committed baseline: `aabf278d0d29f07fa9514d3ff8df4cb52742a7dc`,
tree `a2f228e88a90465c619430f7f27134547e358cad`. This integration inspected
Actor snapshot `5faacb7876621e232ca75077c7bd3400111b2fdd`, tree
`0cf6af957ffe732899b86e067caa82f07ae142a0`, which contains the shared seam,
the three lane deliveries and the desktop reader vocabulary. The integration
edits (the queue-notice reference, the test helpers that read it and these
documents) are uncommitted on that snapshot. The focused checks described
here are local receipts, not the runner's final verification. Independent QA
writes `.arc-verify/phase-0-locality-desktop/qa.md` separately; it is not
cited here. The numbered cases, the exact test mapping and the conditions of
each test are in [closing.md](closing.md#phase-0-locality-and-desktop).

Row outcomes: DEC-003, DEC-004, ADR-002, AT-GUI-01, AT-GUI-04, DEC-022,
DEC-012, G-02 and ADR-005 move Partial → Blocked. Each of their HOST cases has
a named passing test, and the one remaining case of each is its recorded
external case, which was not run, selected or claimed. AT-TRF-03, AT-TRF-12
and DET-016 move Pending → Complete against their finite lists, and DET-011
moves Pending → Blocked on its external WSL case. R-018 keeps Partial and was
not selected. No other row changed.

Boundaries of the evidence. The local-proof container tests and the Docker
controls test are macOS-only and prove the local engine with an injected
listener inventory; no live Docker engine ran, and the hook-route container
tests run the `hook-exec` command the installed hook returns without a vendor
shell in between. The four stage-admission tests run the daemon with
`ARC_TRAFFIC_CPU_BUDGET_MILLIS=4000` and offline stubs; no live GitHub
dispatch or vendor runtime ran. The desktop window close is driven through
the registered `hide_dashboard` command on Tauri's mock runtime, which does
not emit the Destroyed event, so the test delivers it (cycle
`phase-4-closeout` replaced the `lifecycle::close_requested` adapter), and
the daemon's self-reported identity in that test is checked on macOS only; no native tray
click, installed menu bar, real browser or screen was observed. The desktop
reader evidence is three tests joined by one identical record (daemon reply,
registered command, TypeScript reader), not one end-to-end test; the desktop
accepts the HOST_LOCAL projection, shows a container build as an ordinary
local Build and never accepts `LOCAL_CONTAINER`. No customer or revenue
effect is claimed.

Focused checks on the final source, all passing: `cargo fmt --all --
--check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo
test -p` for `arc-detector`, `arc-ipc`, `arc-storage`, `arc-cli`,
`arc-daemon` and `arc-desktop`, every target except the SwiftPM-backed
`traffic_native_tools` targets, with no failed or ignored test (`managed_exec`
181 of 181); the two touched desktop Bun files and the two traceability Bun
files, 44 pass; and `bun scripts/requirements/traceability.ts`, which
reconciles all 316 rows. No test failed in a combined run and passed alone.
The `managed_exec` binary took 137.02 s here (112 s before this mission,
134.79 s in the runner's check after the lanes), so the 60-second per-binary
rule is not met for that binary; the reason it was not split is in closing.md.

Prerequisites not established from this workspace: `av.yaml` returns
`Operation not permitted`, so the configuration in effect and the state of
any configured container targets remain unverified. Runner-owned workspace
tests, desktop checks, per-crate coverage, the architecture harness and the
final review are not claimed here.

| Primary phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- |
| Phase 0 | 40 | 18 | 1 | 8 | 13 |
| Phase 1 | 71 | 13 | 46 | 12 | 0 |
| Phase 2 | 43 | 4 | 8 | 30 | 1 |
| Phase 3 | 108 | 0 | 5 | 103 | 0 |
| Phase 4 | 44 | 0 | 15 | 29 | 0 |
| Phase 5 | 10 | 0 | 1 | 9 | 0 |

## Phase 0 Reaper safety integration evidence

**Historical snapshot:** this section records the preceding Phase 0 Reaper
safety cycle. The nine Phase 0 rows and four Phase 2 rows assessed in the
locality and desktop cycle above still had their earlier statuses at that
stage.

Accepted committed baseline: `86fac84ec77e216f2d86b8c072140ccdf91564b7`,
tree `27635eb500955608140eb71ba557adc5bf5ae371`. This integration inspected
Actor snapshot `40d2ca1735e865da3ea24fb9ab512f5d912f7463`, tree
`5a58415d96c44c0f4f3c5463a635bb99a76cb528`, which contains the shared Reaper
route and the three lane deliveries. One test repair and these documentation
edits are uncommitted on that snapshot. The focused checks described here are
local receipts, not the runner's final verification. Independent QA writes
`.arc-verify/phase-0-reaper-safety/qa.md` separately; it is not cited here.
The numbered cases and exact test mapping are in
[closing.md](closing.md#phase-0-reaper-safety-ownership-and-recovery).

Row outcomes: SAFE-001, NFR-010 and R-007 move Partial → Complete against
their numbered HOST cases. SAFE-007 moves Partial → Blocked: its HOST case
passes and its only remaining case is the external cross-account case, which
needs a real second account and was not run or claimed. AT-SWP-01, AT-SWP-10
and AT-SWP-14 keep their Pending/Outstanding status: no browser-profile GC
crash, confirmed-orphan scenario or operating-system PID reuse was
demonstrated. The stale-identity tests pair a live child with a stale record.

Boundaries of the evidence. The Reaper cases run the built CLI, a real child
and `arc-reaper-daemon-fixture`, which shares production startup and adds an
injected clock, a pass trigger and named faults; no test runs the resident
`arc-daemon` with `ARC_REAPER=process` on its own interval, and the Reaper
stays off unless that switch is set. Foreground protection is reached only
through an injected fault, and the lease and protected conditions are written
into the ownership tables by the test because no production writer exists
yet. The crash tests lose an uncommitted transaction that is still in SQLite's
page cache; a transaction large enough to spill uncommitted frames into the
WAL is not exercised. Scheduled (Traffic, Governor) jobs are not registered
with the Reaper.

Prerequisites not established from this workspace: `av.yaml` and the global
`settings.yaml` both return `Operation not permitted`, also through
`av doctor`. The tracked `av.yaml` blob declares no container-observation
target, but the configuration actually in effect cannot be read, so whether
container targets are configured, and their health, availability and recent
errors, remain unverified. Runner-owned workspace tests, desktop checks,
per-crate coverage, the architecture harness and the final serial run are
also not claimed here.

At the end of that Reaper safety cycle the Phase 0 row counts were 40 total:
18 Complete, 10 Partial, 8 Pending and 4 Blocked, and Phase 2 was 43 total:
1 Complete, 8 Partial, 34 Pending and 0 Blocked. Phases 1, 3, 4 and 5 have not
changed since; the current table is in the
[locality and desktop section](#phase-0-locality-and-desktop-integration-evidence)
above.

## Phase 0 closure integration evidence

**Historical snapshot:** this section records the preceding Phase 0 closure
cycle. SAFE-001, SAFE-007, NFR-010 and R-007 were still Partial at that stage.

Accepted committed baseline: `566db287c54320a49692ac238220b180f21787fe`,
tree `b7622ba1c876b8cc4680358acbd4857ac304cce8`. The first integration
attempt inspected snapshot `282168c41863fab677de50c4d81d95517bfc05a8`, tree
`35658d5ec45e8c584baeecb101b231bad1b5e4fd`, and delivered uncommitted edits.
The preceding repair inspected snapshot `ffd79b71ca0e07f0e5855b87170378f3e7d6f659`,
tree `76eba86d02af69a0b8929e2cde170200424404de`. This repair inspected Actor
snapshot `8795feb3575e0f3f3f175253df6ef696af076bc9`, tree
`350e64fd5d9923bcfc6ecb742d3a5da6d278b202`; its changes are uncommitted on
that snapshot. Focused tests described here are local receipts,
not the runner's final verification or the independent QA report. The finite
lists and exact test mappings are in [closing.md](closing.md).

The preserved **simulated denominator** is **42** (CI01–CI20 and EP01–EP22):
**recognized-remote 42, UNKNOWN 0, false-local: 0** on each detector route.
Those tests inject endpoint facts and do not execute a vendor or remote service.

The separate named **production-path denominator** is **10 unique cases**:
`gh workflow run build.yml`; `gh run watch`; `gh run view`; `git push`; literal
and branch `gitlab pipeline run`; remote `ssh ... make test`; remote Docker
`--context prod build`; remote selected Buildx `build`; and `kubectl exec`
without pod-placement proof. Their two routes each observed **recognized-remote
9, UNKNOWN 1, false-local: 0**. The six cases in
`closing_locality::proven_remote_cases_never_classify_local_on_either_route`,
the one in `proven_gh_remote_is_the_same_inspected_and_executed_child`, the two
remote cases in `gitlab_explicit_public_endpoint_and_unresolved_controls_on_both_routes`,
and the no-placement-proof `kubectl exec` in
`kubectl_without_placement_proof_stays_observed_without_starting_a_probe` are
distinct. The separately tested installed hook executes the same gh case and
is not added again. Local act, same-PC runner, local Docker, ambiguous controls,
other kubectl variants and mixed commands are not part of this denominator.

DET-001 is Complete against its numbered HOST cases. DET-005, SAFE-008 and
NFR-007 are Blocked only on the numbered genuinely external placement cases;
their HOST cases have focused passing evidence. AT-TRF-02 is Complete for
the operator-defined default shell state: the installed hook reaches the real
daemon, and named sh, Bash and zsh tests preserve native behavior, including
continuing-shell line numbers. The earlier high Bash xtrace descriptor and
low descriptor-limit observations are outside that ruling and remain
follow-ups. AT-TRF-12 and
AT-SWP-20 retain their own outstanding statuses; mixed classification is not
stage-by-stage control or sweep protection. No live vendor or GitHub result is
claimed. Runner-owned workspace, desktop, coverage, traceability and harness
checks, independent reviews, and configured-container health remain unverified.

At the end of that Phase 0 closure cycle the Phase 0 row counts were 40
total: 15 Complete, 14 Partial, 8 Pending and 3 Blocked. The other phases have
not changed since; the current table is in the
[locality and desktop section](#phase-0-locality-and-desktop-integration-evidence)
above.

## Endpoint-capture integration evidence, 2026-11-20

**Historical snapshot:** at this preceding endpoint-capture stage the hook passed `gh workflow run build.yml` through and did not link the invocation to ARC classification; DET-001 was also Partial. See the newer Phase 0 closure evidence above for current status.

Current repair provenance: accepted baseline `b8a4da14537adcd44aca68f32ce47557f82f2eef` (tree `555dcfda17be04105c55dead4ad71bd904c5e824`); this Actor's isolated input snapshot `2ae52acf5f852d451a90e94c53ddc1912bbf1641` (tree `73174e2933a8e0fd7529d38ae22370781c86dd8b`). The current capture, fixture and documentation repairs are uncommitted on that snapshot, not part of the accepted baseline.

The focused [combined integration suite](../../crates/arc-daemon/tests/managed_exec/capture_integration.rs) now passes all six tests against the built CLI and real daemon. Its 103 unique source, Git system and competing branch-selection cases per route yield 43 remote, 60 UNKNOWN and zero false-local, with matching classification, locality, uncertainty and reason. The eight branch-selection cases contribute 3 remote and 5 UNKNOWN; both routes check branch `pushRemote`, `remote.pushDefault`, branch `remote` and ambiguous or missing selected destinations. The 103 cases are not added to the overlapping lane fixtures or doubled for the two routes. The held-permit gh and Buildx test passes on the same execution requests. The previously reported 40 UNKNOWN-reason differences are resolved by preserving valid single-leaf context; multi-leaf tests still reject an unproved leaf so another invocation cannot lend it facts.

The [capture subprocess test](../../crates/arc-cli/src/exec/endpoint_context/route_tests.rs) now interposes the existing synthetic interface inventory and checks its exact address and invocation marker for Docker, Buildx and SSH. It passed both without and with a supplied `LLVM_PROFILE_FILE`; that verifies forwarding in an ordinary test, not an instrumented coverage collection. Using `oma-backend`, the focused offline CLI/daemon build, two merge-isolation tests, three endpoint-fixture tests, isolated unresolved-stub test, two tests covering 42 named simulated cases, seven CLI classification compatibility tests and scoped CLI Clippy passed. The two requirements Bun tests passed 29/29. The runner must repeat the workspace and coverage checks on the integrated repair; this focused result is not their receipt.

Earlier final-review repair input: accepted baseline `b8a4da14537adcd44aca68f32ce47557f82f2eef` (tree `555dcfda17be04105c55dead4ad71bd904c5e824`); that Actor's isolated snapshot `dae642379099179f03eef8938011751dee399044` (tree `f3c8ff1891b81098886bea824bdc5777d7fb3ed4`). Its integration test and documentation edits were uncommitted on that snapshot, not part of the accepted baseline. At that time its supplied snapshot and worker refs did not resolve in the isolated checkout.

That earlier focused integration run exercised 103 unique built-CLI/real-daemon cases on each route: 43 remote, 60 UNKNOWN and zero false-local. These included eight competing branch-selection cases (3 remote, 5 UNKNOWN), 31 source cases and 64 system-configuration cases. Its strengthened four-field assertions failed for 40 cases: 7 source, 28 system and 5 branch cases reported `ENDPOINT_AMBIGUOUS` from `exec` versus `UNRESOLVED_COMMAND` from `classify`. Four of six tests failed, including the Kubernetes selection test at a missing-config reason mismatch; held-permit and nonpersistence tests passed. The 95-case counts below predate those branch controls and strict reason checks.

At that earlier repair, two review findings required changes outside the then-assigned ownership: single-leaf context retention in `crates/arc-cli/src/exec/capture.rs` and synthetic inventory for the subprocess in `crates/arc-cli/src/exec/endpoint_context/route_tests.rs`. Those files were not edited in that attempt. The subsequent runner findings assign both repairs to the current task; their current results are recorded above.

That earlier repair's focused checks using `oma-backend`: the offline locked CLI/daemon fixture build passed; the preserved CI01–CI20 and EP01–EP22 detector tests passed; the protocol-1 CLI classification suite passed 7/7; the two requirements Bun files passed 29/29; and scoped daemon-test Clippy, rustfmt and `git diff --check` passed. Its combined integration command failed as described above. These checks do not replace runner-owned integration, desktop, workspace, coverage or harness verification.

The accepted committed baseline is `b8a4da14537adcd44aca68f32ce47557f82f2eef` (tree `555dcfda17be04105c55dead4ad71bd904c5e824`). This integration Actor inspected snapshot `54eee4644f759087e9743d193684e5c2afa4855c` (tree `279c014faf0d27e89b77dde3cd19a35e94db48a3`), which contains the delivered lanes; the integration tests and documentation edits are uncommitted on that snapshot. They are not attributed to the accepted baseline. The focused tests below passed locally; the final-input workspace, coverage, desktop and harness gates remain runner-owned.

The repair Actor inspected snapshot `f2ee6e7dc7bb52b020f7af0701a74e0ead056209` (tree `3453a509e57e4f942ea7c0b30faba36fc7c046f9`); its following test and evidence edits are uncommitted on that snapshot. The runner's two reported coverage failures prompted forwarding `LLVM_PROFILE_FILE` to the isolated route child and preserving it in the strict lifecycle environment comparison, with only the compiler runtime's initialization marker excluded when a profile destination is present. The runner must repeat coverage on the integrated repair. The reported stray profile was tracked in this Actor snapshot but untracked in the source worktree. The Actor removed its local copy, but the source worktree denied both quarantine-directory creation and removal with `Operation not permitted`; the source copy must be handled before the next coverage measurement. Its SHA-256 is `b2bbd4ec8e4ab4030486ec6d382e224f441b91d187bfe83cc54d438a39a4429a`, and identical bytes remain in the Actor snapshot.

Repair checks using `oma-backend`: the offline locked CLI/daemon fixture build passed; the lifecycle and shell-capture tests passed with and without a supplied `LLVM_PROFILE_FILE`; kubeconfig unit tests passed 3/3; the combined daemon suite passed 3/3; the two simulated-denominator tests passed; and the CLI compatibility suite passed 7/7. The two requirements Bun tests passed 29/29, scoped Rust formatting and `git diff --check` passed. Supplying a profile filename to an ordinary test confirms environment forwarding, not a coverage run; instrumented verification belongs to the runner.

The preserved [CI01–CI20](../../crates/arc-daemon/tests/managed_exec/remote_ci.rs#ci01_through_ci20_remote_denominator_is_zero_false_local_on_both_routes) and [EP01–EP22](../../crates/arc-daemon/tests/managed_exec/remote_endpoints.rs#named_simulated_srs_endpoint_denominator_has_zero_false_local) are **42 named simulated remote fixtures**: on each shell and argv detector route, 42 were recognized remote, 0 were UNKNOWN and 0 were false-local. EP20–EP22 inject pod-placement facts; a kubeconfig API endpoint by itself cannot prove placement. The two routes are observations of the same 42 fixtures, not 84 independent fixtures or the complete official trigger inventory.

The earlier [combined built-CLI and real-daemon tests](../../crates/arc-daemon/tests/managed_exec/capture_integration.rs) exercised **95 fixture cases** on both `exec` and `classify`: 40 recognized remote, 55 UNKNOWN and 0 false-local on each route. This comprised [31 source-selection cases](../../crates/arc-daemon/tests/managed_exec/capture_integration/endpoints.rs#both_routes_use_offline_source_selection_and_conservative_uncertainty) (12 remote, 19 UNKNOWN) and [64 Git system-configuration cases](../../crates/arc-daemon/tests/managed_exec/capture_integration/git_system.rs#git_system_configuration_is_consistent_across_both_cli_routes) (28 remote, 36 UNKNOWN); routes and overlapping lane fixtures are not added to the denominator. Named bare-push controls include `bare_remote_origin_fallback`, `bare_local_origin_fallback`, `bare_ambiguous_pushurls`, `bare_branch_remote` and `bare_branch_local`; the local and ambiguous controls are UNKNOWN/OBSERVE. Seven source cases and 28 system cases have different UNKNOWN reasons (`ENDPOINT_AMBIGUOUS` for exec, `UNRESOLVED_COMMAND` for classify); class, locality and uncertainty agree. Homes, repository, configuration and stubs are temporary. The combined fixture and `capture_endpoints.rs` interpose a fixed synthetic interface inventory; the combined SSH controls verify both routes reach it. The unresolved SSH, Docker and kubectl stub executions use an isolated home and explicit empty or fixture configuration locations; SSH uses a missing `-F` file instead of default account discovery.

The preceding repair inspected Actor snapshot `848af273d81af7528cba59afb664a40554414a14` (tree `175ef324a371ea24ed9bcc3b3b61f2a4ba30e4b8`); its shared-capture, test and documentation changes were uncommitted on that snapshot. The [Kubernetes selection test](../../crates/arc-daemon/tests/managed_exec/capture_integration/endpoints.rs#kube_selection_is_observed_in_both_cli_routes_without_inferring_placement) observes the captured facts of actual built-CLI processes through an injected debug-only in-memory Unix datagram observer. Six positive controls verify current and explicit contexts, environment file ordering and explicit-file precedence on both routes; three missing, conflicting or unsupported controls emit no API fact. All nine remain UNKNOWN/OBSERVE because none supplies pod-placement evidence. They overlap the source-selection inventory and are not added to its 95-case denominator. A multi-leaf shell control and focused capture tests show that an unknown leaf cannot lend its facts to another leaf. The [separate nonpersistence test](../../crates/arc-daemon/tests/managed_exec/capture_integration/endpoints.rs#kube_api_endpoints_are_not_persisted_by_either_cli_route) confirms that the two synthetic endpoints appear in neither route's response nor the daemon database, journal or output files. The observer is absent from release builds and does not write facts to a file.

On that preceding repair's edits, the offline CLI and daemon fixture build passed; the combined integration tests passed 5/5, endpoint-lane tests 3/3, isolated unresolved stubs 1/1, shell capture tests 2/2, retained simulated-denominator tests 2/2 and CLI classification compatibility tests 7/7. The two requirements Bun files passed 29/29. Scoped CLI and daemon-test Clippy passed with warnings denied. The runner owns final-input workspace, desktop, coverage and architecture-harness verification.

The subsequent runner workspace check failed on an outdated Kubernetes shell-capture expectation; the arc-cli test target also failed in two isolated reruns. That repair inspected Actor snapshot `7d27168dabd1ab20ce7d5cee57af691ca00ffd05` (tree `97143f5eed78bd96e78c95e26df1ecd9e2e9229d`); its changes to [the route test](../../crates/arc-cli/src/exec/endpoint_context/route_tests.rs) and this documentation were uncommitted on that snapshot. Its focused route test passed while checking the retained API fact, UNKNOWN/OBSERVE and isolation across two parsed leaves in either order. Both existing capture-merge tests also passed. At that snapshot, the Docker and SSH cases still read the host interface inventory through `getifaddrs`; the later repair and its focused check are described above.

The independent [QA report](../../.arc-verify/endpoint-capture/qa.md) also identifies a separate static deadline risk on its reviewed snapshot: the 1,800 ms preparation deadline starts before endpoint capture, which can wait up to five seconds. On this repair snapshot, `exec/run.rs` and `exec/preparation.rs` still have that ordering and `arc-ipc/src/client.rs` stops before connecting if the deadline has elapsed. A delayed capture could therefore cause a healthy daemon to be bypassed; no delayed-capture runtime reproduction was performed here. The operator assigned that product gap to a later cycle. QA describes its own earlier snapshot and is not refreshed by this integration repair.

The [held-permit test](../../crates/arc-daemon/tests/managed_exec/capture_integration/held.rs#gh_and_buildx_same_execution_bypass_held_permit_and_buildx_cli_is_metered) runs a separate local `cargo build` fixture through `arcctl` until its child reaches a barrier. While its Build permit is held, the same direct gh execution is recorded REMOTE_CI and an offline Buildx execution is recorded REMOTE_EXEC; each stub runs once and neither adds a queue entry or reservation. The Buildx job's recorded Meter summary exposes its local CLI child's CPU usage separately; its native waited-descendants scope is Partial and does not measure remote builder CPU. The focused [protocol-1 compatibility tests](../../crates/arc-cli/tests/classification.rs#older_peer_receives_a_legacy_request_and_unproved_remote_stays_unknown) passed. No live service or vendor execution was used.

**Historical selected rows Complete: 1 of 6** (AT-TRF-04). DET-005, SAFE-008 and NFR-007 remain Partial because the complete remote-compute/official-trigger inventory has not been established. AT-TRF-02 and DET-001 retain the gaps above. The AT-TRF-04 transition is Pending/Outstanding → Complete: Phase 2 acceptance changes to 1 Complete, 1 Partial and 5 Pending; the TRF family changes to 3 Complete, 7 Partial and 2 Outstanding. Across all primary rows the result is **316 = 27 Complete + 94 Partial + 24 Unverified + 171 Outstanding**, with zero Blocked.

## Test-performance integration evidence, 2026-11-18

The accepted committed baseline is `d442148226b4dbaea98fd13c497b9b43e5264e8f`. This integration Actor inspected snapshot `34f72b86d3042303ca2de48161a414dd6215f2fa`, whose tree contains the lane deliveries; this documentation update is uncommitted on that snapshot. The delivered test changes are not attributed to the committed baseline.

The [native scenarios](../../crates/arc-daemon/tests/traffic_native_tools/scenarios.rs) remain shared by the daemon and [registered desktop bridge](../../apps/desktop/src-tauri/tests/traffic_native_tools.rs). The test fixtures prepare a Go cache seed once per binary with private writable copies, relocate a prepared CMake tree for each case, and [prepare SwiftPM trees in place](../../crates/arc-daemon/tests/traffic_native_tools/swift/pool.rs) by build/test form for exclusive leasing and same-path reuse. The [Bun repository cases](../../crates/arc-daemon/tests/traffic_bun_scripts/repository.rs) retain the real build, typecheck and lint assertions. The [child supervisor](../../crates/arc-daemon/tests/support/child_watchdog.rs) bounds named fixture waits and cleanup, while the [CLI robustness cases](../../crates/arc-daemon/tests/traffic_cli/robustness.rs) observe the queued state before release. These are test-support changes; they add no product requirement completion.

The preceding runner integration review reported both native binaries, including SwiftPM and registered bridge cases, passing on its reviewed inputs. Final-input integration, clean-checkout preparation, coverage, architecture-harness reuse and the second full workspace execution remain runner-owned. The operator waived only the original 360-second limit; the remaining criterion and the replacement two-run regression guard remain in force. See the [cycle contract](../../.arc-verify/test-performance/contract.md); independent QA owns its separate review.

## Agent-hook integration evidence, 2026-11-17

The accepted committed source baseline is `7f9987c1c26ff72fb010c773e3cfc4995a8daacc` (tree `0b3e6582cba0eb228e7b6c7f2c621a11ab29bd4f`). The first integration attempt inspected snapshot `e2581165621348b88d3bab7f4044ec0bb4ef04ee` (tree `609b0b4b8e39a5df78ab155a7e4af8da15e615e1`) and made uncommitted dispatcher, test and traceability edits there. An earlier repair attempt inspected snapshot `f613d951ba2f20232f274f8c23eed130b9dc1cab` (tree `e85697035974cbbd9222f0bd9499acd8c9fce162`), which includes that overlay. Neither snapshot's overlay is attributed to the accepted baseline.

The latest integration repair starts from Actor snapshot `ee20ae6ac65647488a4c0aadbc69a1092e9e10b9` (tree `8e2e15125ffb122480331c168f1c9cd9b9d42c42`); its edits are uncommitted on that snapshot. The recent-fifty test invokes the actual `arcctl job status` against the production daemon with a macOS test-only clock interposer, retaining all 50 exact outcome and truncation assertions. The shared-deadline test first verifies two distinct completed exit-17 lifecycle records, then a synchronized peer advances that CLI clock after the first detail request and checks that no second lookup opens. The production binary retains its system clock and 250 ms budget. Final-input runner checks remain pending.

Latest focused checks: `cargo build -p arc-cli --bin arcctl --bin arc-exec-fixture -p arc-daemon --bin arc-daemon`, `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` passed. `cargo test -p arc-daemon --test traffic_cli` passed 78/78 in 62.96 seconds; no new test binary was added. The two traceability Bun files passed 29 tests and `scripts/coverage/accounting.test.ts` passed 32. Intermediate Clippy runs caught type-complexity and unused-unit lints in the repair; both were fixed. These focused checks do not replace the runner's final-input gates. The latest earlier workspace receipt recorded 1,052.642 seconds on different inputs, above the 360-second goal.

Prior repair verification on uncommitted edits to Actor snapshot `a48338e6804d0ae083324faf98e9919a1d5441d4` (tree `c2e0230a9114c8c4345bdbce1f62ea5092488395`) used `oma-backend`; Serena was unavailable, so named paths were read directly. `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` passed; Clippy emitted nonfatal `ts-rs` attribute notices. `cargo test -p arc-cli --bin arcctl` passed 111 tests, `cargo test -p arc-cli --test binary` passed 20, and `cargo test -p arc-daemon --test traffic_cli` passed 78 in 62.32 seconds. The two daemon cases each passed alone and while two owned CPU-load processes ran; those processes were reaped. Those prior edits exercised the source-including `arc-exec-fixture` status entry. The traceability Bun tests passed 29, and its validator reconciled all 316 rows. These are historical results; coverage, integration, desktop and full-workspace verification are runner-owned.

The shared CLI dispatcher connects the Claude and Cursor implementations and passes events through when duplicate JSON keys, fractional values or integers outside the exact integer representation prevent a safe whole-input update. The earlier agent-hooks snapshot used unconditional pass-through; the current handlers rewrite the two exact literals `cargo build` and `bun run build` on their supported local surface and pass other commands through. The unchanged VND-007, TRF-001 and AT-TRF-01 row evidence below describes the earlier snapshot. An earlier Actor reported Claude Code `2.1.326` and Cursor `3.29.9` with `--version` only. [Claude's reference](https://code.claude.com/docs/en/hooks) says a replacement input is evaluated against permission rules and auto mode may deny it; [Cursor's reference](https://cursor.com/docs/hooks) documents cloud execution of project hooks and a permission-bearing response whose `ask` is not enforced for `preToolUse`. Neither version observation nor the fixture response proves live vendor acceptance.

The focused daemon test `cargo test -p arc-daemon --test traffic_bun_scripts agent_hooks_` passed two controlled event-fixture orders in 6.87 seconds on the first attempt's edited snapshot (two isolated worker entries were ignored by the outer harness and exercised by their parent tests) using real Cargo and Bun/Vite, a production daemon, synchronized FIFO release and SQLite permit transition witnesses. Each recorded zero second starts before release, high-water one, one start per command and zero active permits at completion; SQLite and CLI diagnostics were reconciled with the direct IPC read. [Registered desktop-bridge variants](../../apps/desktop/src-tauri/tests/traffic_bun_scripts.rs) use the same cases and remain runner-owned and unverified in this Actor workspace. The [CLI semantics fixture](../../crates/arc-cli/tests/binary.rs) compares direct and transformed commands for cwd, supplied non-UTF-8 environment and lineage, stdin, stdout, child stderr and exit 17. Review found its previous stderr assertion allowed arbitrary extra bytes. The revised assertion requires the exact child message once and permits only the complete known `TRACKING_UNAVAILABLE` diagnostic, or no diagnostic because delivery is best effort. The revised target passed on this repair's working tree. Its executable tool fixtures are not real Cargo or Bun binaries.

The runner's earlier Bun inventory gate identified unused `crates/arc-cli/src/hooks/claude.rs` and `crates/arc-cli/src/hooks/cursor.rs` stubs as unclassified source. The dispatcher already imports the delivered `agent_hooks` implementations, so this repair removes the obsolete stubs rather than changing the inventory classifier. The runner must repeat its integrated gate on the delivered repair.

Repair checks: `cargo test -p arc-cli --test binary` passed 16 tests in 2.38 seconds, with two isolated worker entries ignored by the outer harness and exercised by their parents. `bun test scripts/coverage/accounting.test.ts` passed 30 tests, including all three inventory and freshness cases that failed the earlier runner gate. `bun test scripts/requirements/traceability-parser.test.ts scripts/requirements/traceability.test.ts` passed 29 tests and reconciled the phase arithmetic. `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` passed; Clippy emitted nonfatal `ts-rs` attribute notices. These focused results are not a substitute for the runner's integrated gate or final-input coverage.

At the earlier inspection, the mission source worktree's HEAD was the accepted baseline and the two obsolete stubs and `contract.md` were untracked there, although all three were tracked in that Actor snapshot. Their Git blob hashes matched that snapshot: Claude stub `0f4137bcad6a72bc0d83c2ff68781e6ae3066c6a`, Cursor stub `315d8dcb3b083a1b629ee6462e637196fdb76d39`, and contract `164dca7434e7295453209fd7bde89832fcee75c3`. In the current Actor snapshot, those obsolete stubs are absent and both `contract.md` and `qa.md` are tracked. The QA report remains the once-written record of its own reviewed snapshot under the operator's 19:55Z ruling. A direct read of `av.yaml` returned `Operation not permitted`, so configured container targets and their health remain unconfirmed.

The integration Actor used `oma-backend`. On the first attempt's edited snapshot, `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` passed (Clippy emitted nonfatal `ts-rs` attribute notices). Focused `arc-cli` targets passed: `--bin arcctl` 108 tests, `--test binary` 15, `--test agent_hooks_claude` 10 and `--test agent_hooks_cursor` 27. The separate ignored worker entries were exercised by their parent tests. The two traceability Bun files passed 29 tests, and `git diff --check` passed outside inaccessible `av.yaml`. These are prior-attempt results, not a runner receipt for this repair.

An intermediate focused rerun failed both orders after a cleared HOME caused the `mise` Node shim to reject its untrusted configuration. The fixture now resolves the real Node executable and explicitly supplies its test PATH; both orders subsequently passed. The actor temporarily linked the mission workspace dependencies to run the real-tool fixtures and removed those two helper links before delivery.

The performance-lane handoff reports focused repairs for Python SIGINT readiness, killed-owner witness publication, isolated SIGPIPE restoration, owned-tree stop observation and same-run Meter calibration; at that handoff the recent-fifty test still used the real clock. It records these follow-ups for QA: `go_ordered_pairs` at `crates/arc-daemon/tests/traffic_native_tools/witnesses.rs:138` (synchronization timeout), `interrupted_go_fixture_reaps_native_descendants` at `go/cleanup.rs:54` (empty PID parse), `swift_direct_timeout_terminates_and_reaps_the_owned_tree` at `swift/process_tests.rs:168` (Other instead of TimedOut), and `scripts/harness/coverage-reuse.test.ts:263` (default timeout). Further work includes the Go descendant-registration gap, unbounded fixture-lock acquisition, Meter/notice clock injection and descendants retaining probe output pipes. Under the operator's installer ruling, the post-comparison race, cross-user/privileged invocation, restrictive ownership/ACL case, watchdog descendant cleanup and vendor schema forms not written by the installer remain installer-hardening follow-ups. These are recorded for the concurrent QA owner; they are not final-input verification results.

The operator reported a prior clean workspace run in 1,047.615 seconds, with integration, desktop, post-workspace hygiene, all 11 coverage floors and same-input harness reuse passing on an earlier tree. The under-six-minute goal remains unmet and is deferred to the next cycle. Final-input runner checks and configured-container health remain unverified on this repair. Production literal rewrites were undelivered on that earlier repair snapshot; the current bounded rewrites are described above. Live vendor compatibility remains unproven. No adoption, savings or revenue were measured.

## Meaning of status, evidence and cycle

| Status | Assessment | Interpretation |
| --- | --- | --- |
| Complete | Complete | The stated requirement behavior or catalog decision has affirmative focused execution evidence for the delivered supported implementation. This is not a final-gate, entire-phase, Windows or full-product completion claim. |
| Partial | Partial | Concrete execution/source evidence covers a named subset; the remaining SRS scope is stated. |
| Pending | Unverified | Implementation/measurement may exist, but the required current execution, calibration or external observation is not established. |
| Pending | Outstanding | The full obligation has no delivered acceptance in this mission and remains future scope. This does not assert that all related source is absent repository-wide. |
| Blocked | Blocked | A required prerequisite prevents assigned acceptance. No primary row is placed here merely because broader work is outside this slice. |

The Assessment column separates **unverified** from **outstanding** while preserving task-13's exact status vocabulary. Tables below report both forms. Each row's Cycle identifies the assessment that last updated its evidence. Historical cycle receipts are retained separately in the provenance ledger with their own dates, heads and verification boundaries; they never silently certify current source.

Earlier evidence cells use repository-root-relative paths; source links are relative to this document. Amendment 15's maintained validator checks only declaration/row ID completeness and uniqueness and inventory/phase/status arithmetic. Narrative, provenance, selectors, cross-reference reasons and cycle labels do not affect validity; independent review assesses their truth. Historical receipts remain historical, and current focused checks do not establish final-gate completion.

Supported scope includes direct local Cargo build/test/clippy/fmt, supported one-shot Bun tests and bounded Bun-script graphs, plus the finite native-argv Python TEST forms documented in [managed execution](../managed-exec.md#python-test-commands): `pytest`, `python -m pytest` and `python -m unittest`, discovery, core selectors and lexical virtual-environment executable paths. Python uses negotiated protocol-1 capabilities and the existing TEST window, global resource budget, SQLite writer, managed execution and Meter. Unresolved Python forms remain non-blocking UNKNOWN/OBSERVE bypass; literal command-text classification is unchanged. Pressure in deterministic Critical scenarios is explicitly injected through the production daemon/Meter seam; separate actual SystemSource observations show macOS Normal sampling. Native mixed-tool fixtures establish correctness, not responsiveness, adoption or profitability. No native Critical OS event, calibrated throughput/latency benefit, human usability study, external browser launch, distribution or revenue result is inferred. The [native contract](../../.arc-verify/native-tool-families/contract.md) adds only `go build/test/vet`, `swift build/test`, `cmake --build` and `ctest` native argv, with finite selectors/options/paths and a single `traffic.native-tools` extension. The shared [ordered descriptors](../../crates/arc-daemon/tests/traffic_native_tools/descriptors.rs) enumerate 14 same-class arrival-order cases through both daemon and registered readers; current execution and environmental failures remain explicit in gates.

## Primary phase rule

Primary phases follow [SRS §22](ARC_SRS_2026-11-06.md#22-구현-로드맵-및-단계별-definition-of-done), not priority P0/P1/P2. Phase 0 owns core/IPC/locality foundations; Phase 1 owns basic Meter/Traffic and this Governor slice; Phase 2 owns full vendor/tool-family extension; Phase 3 owns Sweeper, ownership/deletion and telemetry consent; Phase 4 owns adaptation, detailed UX/accessibility/localization and performance polish; Phase 5 owns stable cross-platform release/packaging and final platform budgets.

A cross-phase obligation has one primary owner for counting. Examples: DET-003 is Phase 2 because its complete nine-family catalog exceeds the Phase 1 direct-tool subset; TRF-011/POL-005 are Phase 4 despite the Phase 1 Critical hold; NFR-018 and NFR-021 are Phase 3 because their complete scope includes Sweeper/GC; AT-GUI-02 is Phase 4 because its full Settings catalog includes learning; NFR-017 and G-08 are Phase 5 final-platform obligations. Cross-reference appearances never add another primary row or completion.

## Requirement inventory

SRS declaration text is retained to make every ID independently reviewable. Evidence qualifies the execution boundary rather than changing the requirement.

### Vendor integration

| Requirement ID | SRS declaration | Source | Acceptance-test ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| VND-001 | 11종 자동 탐지 · 미설치와 설치된 버전을 구별 | [§5.6, L456](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-01 | Phase 2 | Complete | Complete | [Items 1-29](closing.md#vnd-001--11-vendor-detection) pass through a real daemon's `plugins.catalogue.v1.list` with a temporary HOME, a fixture-only PATH and system root and recording stubs, in [plugins_detection](../../crates/arc-daemon/tests/plugins_detection.rs) (`vnd_001_items_01_to_11_nothing_installed_is_not_installed_in_every_documented_scope`, `vnd_001_items_12_to_22_user_install_reports_its_version_and_runs_only_the_documented_query`, the `vnd_001_item_23` to `vnd_001_item_27` tests, `full::vnd_001_item_28_detection_writes_nothing_and_runs_only_documented_queries`, `full::vnd_001_item_29_arcctl_json_is_the_daemon_record_for_its_working_directory`). The desktop half of item 29 is [daemon_bridge plugins](../../apps/desktop/src-tauri/tests/daemon_bridge_support/plugins.rs) `plugins_registered_bridge_and_arcctl_json_return_the_same_daemon_record`. Item 30, a real installed vendor, is EXTERNAL and was not run. | phase-2-vendor-catalogue-2026-11-26 |
| VND-002 | 각 벤더의 User/Workspace 범위 분리 · 설정 파일 임의 손상 없음 | [§5.6, L457](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-01, AT-PLG-03 | Phase 2 | Complete | Complete | [Items 1-3](closing.md#other-phase-2-rows) pass: item 1 in `arc-cli --test binary` `hooks_install::real_cli_dispatches_both_installers_for_user_and_workspace` (Claude Code, Cursor); item 2 in `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes` (built `arcctl`, Codex user and workspace scopes, with and without an existing PreToolUse list); item 3 in the eight lane round-trip tests (`vendor_lane_a` `<vendor>_vnd_002_vnd_005_at_plg_01_install_health_and_verbatim_undo_restore_both_scopes` for qwen-code, grok-build and antigravity; `vendor_lane_b` `kiro_install_and_uninstall_restore_both_scopes_with_consent_and_verbatim_undo`, `command_code_install_and_uninstall_restore_both_scopes_with_consent_and_verbatim_undo` and `deepseek_harness_install_and_uninstall_restore_the_profile_layer_with_consent_and_verbatim_undo`, whose one documented scope is the profile layer; `vendor_lane_c` `pi_notice_dry_run_health_and_undo_restore_both_scopes_byte_for_byte` and `opencode_notice_dry_run_health_and_undo_restore_both_scopes_byte_for_byte`). Item 4, real vendor installs, is EXTERNAL. Cycle `phase-2-vendor-adapters`. | phase-2-vendor-adapters |
| VND-003 | 네이티브 확장 패키징 · 수동 편집 없이 설치 가능한 경로 존재 | [§5.6, L458](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-01, AT-PLG-02 | Phase 2 | Blocked | Blocked | [Items 1-2](closing.md#other-phase-2-rows) pass for the seven vendors whose SRS §5.3 row names a package format. Built `arcctl plugins package <id>` generates each package with only its documented keys, deterministically, and one built `arcctl plugins install <id>` installs it into a temporary HOME with the consent notice, dry run, trust review and no manual edit; the printed Undo restores every user file byte for byte: `arc-cli --test vendor_packages_a` `claude_code::vnd_003_claude_code_package_generates_installs_governs_and_undo_restores`, `qwen_code::vnd_003_qwen_code_package_generates_installs_exec_governs_and_undo_restores` and `antigravity::vnd_003_antigravity_package_generates_installs_governs_and_undo_restores`; `vendor_lane_b` `package_pi::vnd_003_pi_allowed_keys_determinism_install_single_start_and_byte_exact_undo`, `package_opencode::vnd_003_opencode_allowed_keys_determinism_install_single_start_and_byte_exact_undo` and `package_deepseek_harness::vnd_003_deepseek_harness_allowed_keys_determinism_install_single_start_and_byte_exact_undo`; codex in `codex_package` (`at_plg_02_*`, `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one`) and `plugin_update` `apply::vnd_016_a_correctly_signed_update_installs_the_new_bytes` and `marketplace::vnd_016_a_user_codex_marketplace_is_restored_byte_for_byte`. Where the vendor loads a hook from the package (all but Qwen, whose extension format documents none), the installed hook answers through a real daemon under a held Build permit with one unchanged start. Cursor, grok-build, kiro and command-code name no package format in §5.3; their path is `arcctl hooks install <id>` (DEC-021 item 2). Blocked: item 3, installation by the real vendor's extension manager, is EXTERNAL. Cycle `phase-2-packages-sdk`. | phase-2-packages-sdk |
| VND-004 | Capability Declaration · 지원하지 않는 Hook은 `unsupported`로 명시 | [§5.6, L459](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-01, AT-PLG-04 | Phase 2 | Complete | Complete | [Items 1-7](closing.md#vnd-004--capability-declaration) pass in the arc-daemon unit tests `descriptors::tests::each_vendor_has_one_valid_descriptor_within_the_status_cap` and `adapters_declare_only_their_tested_paths_and_ranges`, in [plugins_descriptors](../../crates/arc-daemon/tests/plugins_descriptors.rs) `served_descriptors_and_resolutions_are_the_rust_catalogue`, in [plugins_cli](../../crates/arc-cli/tests/plugins_cli.rs) `cli_json_is_the_rust_catalogue_and_matches_the_desktop_request_form`, in the Bun plugins contract and view cases, and in the registered-bridge parity test. One descriptor per vendor; unimplemented hooks are `unsupported`; nothing is above `contract-test` and nothing is `release-eligible`. Since cycle `phase-2-vendor-adapters` all 11 vendors have an adapter, the eight new ones at `contract-test` only on their lane-tested paths and with no tested range (arc-daemon unit `descriptors::tests::the_eight_phase_2_adapters_declare_their_proven_paths_and_no_range`), so item 3 applies to no vendor. Item 8 is EXTERNAL. | phase-2-vendor-catalogue-2026-11-26 |
| VND-005 | 이전 Hook 설정 무손실 보존 · 추가 후 제거 시 무관 설정 동일 | [§5.6, L460](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-03 | Phase 2 | Complete | Complete | [Items 1-2](closing.md#other-phase-2-rows) pass: item 1 in `hooks_install::real_cli_dispatches_both_installers_for_user_and_workspace`; item 2 in `arc-cli --test binary` `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes` (Codex: the user's hook order and unrelated settings kept, the original bytes restored, the PreToolUse key ARC created removed) and the eight lane round-trip tests named under VND-002 (install then the printed Undo restores every file byte for byte in both scopes). The Codex and shared `json_hooks` installers now remove the containers and file their install created. Item 3, real vendor settings, is EXTERNAL. Cycle `phase-2-vendor-adapters`. | phase-2-vendor-adapters |
| VND-006 | 단일 데몬 연결 · 3개 플러그인 설치해도 데몬 하나 | [§5.6, L461](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-TRF-01, AT-PLG-01 | Phase 2 | Complete | Complete | [Items 1-2](closing.md#vnd-006--one-daemon) pass in [plugins_single_daemon](../../crates/arc-cli/tests/plugins_single_daemon.rs) `vnd_006_three_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`. Built `arcctl hooks install` installs the Claude Code, Codex and Cursor hooks in one temporary HOME, and each hook-exec command reaches one daemon (one socket, job records 1 → 2 → 3). A second daemon start is then refused by the instance lock. Seam: `seam_second_daemon_start_is_refused_by_the_instance_lock`. Item 3, real sessions, is EXTERNAL. | phase-2-vendor-catalogue-2026-11-26 |
| VND-007 | Disabled 시 완전 우회 · 명령 정상 통과, ARC side-effect 없음 | [§5.6, L462](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 2 | Complete | Complete | [Items 1-2](closing.md#other-phase-2-rows) pass in `arc-cli --test binary` `plugin_switch::vnd_014_cursor_off_passes_through_unchanged_and_claude_code_and_codex_are_managed`, `plugin_switch::vnd_014_claude_code_off_passes_through_unchanged_and_codex_and_cursor_are_managed` and `plugin_switch::vnd_014_codex_off_passes_through_unchanged_and_claude_code_and_cursor_are_managed`. With one vendor OFF through built `arcctl plugins disable`, its installed hook gives the documented pass-through response, the offline stub runs once with unchanged arguments, cwd, environment, streams and exit status, and SQLite row counts of every ARC table that touches jobs and events are unchanged. Cycle `phase-2-vendor-lifecycle`. | agent-hooks-2026-11-17 |
| VND-008 | 설치 권한·후크 실행 위험 고지 · 동의 없는 system-level 등록 금지 | [§5.6, L463](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-03 | Phase 2 | Complete | Complete | [Items 1-2](closing.md#other-phase-2-rows) pass in `arc-cli --test binary` `install_consent::vnd_008_notice_precedes_the_first_write_while_the_installer_waits_at_the_held_lock`, `install_consent::vnd_008_dry_run_prints_the_notice_and_writes_nothing`, `install_consent::vnd_008_system_global_and_managed_scopes_are_rejected` and `install_consent::vnd_008_no_install_dry_run_or_failed_install_writes_a_system_or_global_path`, for Claude Code, Codex and Cursor. ARC offers no system-level scope. Cycle `phase-2-vendor-lifecycle`. | governor-2026-11-13 |
| VND-009 | Session / Tool call 연결 · 중복 이벤트도 하나의 작업에 귀속 | [§5.6, L464](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-TRF-09, AT-PLG-01 | Phase 2 | Blocked | Blocked | Blocked on an external condition (owner ruling, 2026-12-08): Kiro publishes no tool-call id. [Items 1-2](closing.md#other-phase-2-rows) pass for ten of the 11 vendors, through the installed hook, built `arcctl`, a real daemon and the offline `cargo` stub: `arc-cli --test vendor_lane_c` `vnd_009::vnd_009_claude_code_duplicate_event_joins_the_same_job`, `vnd_009_codex_duplicate_event_joins_the_same_job` and `vnd_009_cursor_duplicate_event_joins_the_same_job`; `vendor_lane_a` `<vendor>_vnd_009_at_plg_01_rewrite_waits_runs_once_unchanged_and_a_duplicate_joins_its_job` for qwen-code, grok-build and antigravity; `vendor_lane_b` `kiro_guard_denies_and_the_named_managed_command_runs_once_under_the_held_permit`, `command_code_guard_denies_and_the_named_managed_command_runs_once_under_the_held_permit` and `deepseek_harness_plugin_denies_and_the_named_managed_command_runs_once_under_the_held_permit`; `vendor_lane_c` `pi_managed_command_waits_on_a_held_permit_and_a_redelivered_tool_call_joins_the_same_job` and `opencode_managed_command_waits_on_a_held_permit_and_a_redelivered_event_joins_the_same_job`. A redelivery gives the same domain-separated event key, runs once and is recorded as a duplicate on the existing job; no raw id is stored. DeepSeek Harness is keyed by the documented `rootCallId` and `callId`; OpenCode per event object. Kiro documents no tool-call id (kiro.dev/docs/hooks/types): its test shows the documented payload gives an unkeyed managed command that is not attributed to Kiro. Cycle `phase-2-vendor-adapters`. Remaining: the Kiro part of items 1-2 (EXTERNAL: a tool-call id in Kiro's documented hook payload); not run or claimed. | partial-reclassification-2026-12-08 |
| VND-010 | 업데이트·Rollback · 부정합 시 이전 설정 복구 | [§5.6, L465](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-03 | Phase 2 | Blocked | Blocked | [Item 1](closing.md#other-phase-2-rows) passes in `arc-cli --test binary` `install_transaction::vnd_010_post_write_verification_failure_restores_the_previous_pair` and `install_transaction::vnd_010_concurrent_change_between_snapshot_and_commit_restores_the_previous_pair`, for Claude Code, Codex and Cursor, with the other two vendors byte-identical. Blocked: item 2, a real vendor update and rollback, is EXTERNAL. Cycle `phase-2-vendor-lifecycle`. | governor-2026-11-13 |
| VND-011 | 마켓 카탈로그 정보 · 이름/요약/지원 OS/권한 설명/CTA 완비 | [§5.6, L466](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-02 | Phase 2 | Blocked | Blocked | [Item 1](closing.md#other-phase-2-rows) passes in `arc-cli --test plugins_cli` `catalogue_info_cli::plugins_list_json_and_text_show_catalogue_info_for_all_eleven_vendors`, `arc-daemon --test plugins_descriptors` `catalogue_info::served_catalogue_info_is_the_rust_info_for_all_eleven_vendors` and `catalogue_info::protocol_1_peer_receives_the_old_catalogue_shape_while_info_is_advertised`, and the Bun VND-011 Plugins card case. The eight vendors without an adapter get a call to action that is not an install command. Blocked: item 2, a real marketplace listing, is EXTERNAL. Cycle `phase-2-vendor-lifecycle`. | governor-2026-11-13 |
| VND-012 | Health check · 실제 명령 관찰/실행 경로 통과 확인 | [§5.6, L467](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-01 | Phase 2 | Complete | Complete | [Item 1](closing.md#other-phase-2-rows) passes in `arc-cli --test plugins_cli` `health::health_passes_each_installed_hook_and_reports_an_absent_one_not_installed`, `health_switch::health_reports_off_for_a_switched_off_vendor_and_pass_for_the_others` and `health::health_without_a_running_daemon_fails_with_a_reason_and_runs_nothing`: built `arcctl plugins health --json` runs each installed ARC hook command with a PreToolUse probe, confirms the managed rewrite and one recorded daemon job, and reports a switched-off vendor `off`. Cycle `phase-2-vendor-lifecycle`. | governor-2026-11-13 |
| VND-013 | Runtime compatibility · 최신 벤더 버전에서 호환성 테스트 | [§5.6, L468](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-01, AT-PLG-04 | Phase 2 | Blocked | Blocked | [Item 1](closing.md#other-phase-2-rows), a compatibility test against each vendor's latest released version, is EXTERNAL and is the row's only item, so the row is Blocked under rule B. No real vendor version was run. Cycle `phase-2-packages-sdk`. | phase-2-packages-sdk |
| VND-014 | 플러그인 개별 Switch · OFF 후 해당 벤더 이벤트 수신 제외 | [§5.6, L469](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 2 | Complete | Complete | [Items 1-2](closing.md#other-phase-2-rows) pass in `arc-cli --test binary` `plugin_switch::vnd_014_cursor_off_passes_through_unchanged_and_claude_code_and_codex_are_managed`, `plugin_switch::vnd_014_claude_code_off_passes_through_unchanged_and_codex_and_cursor_are_managed` and `plugin_switch::vnd_014_codex_off_passes_through_unchanged_and_claude_code_and_cursor_are_managed`: the OFF vendor is not received, the other two are rewritten, admitted and recorded, and ON restores the rewrite. The registered bridge passes `daemon_bridge` `plugin_switch::plugin_switch_registered_bridge_changes_one_vendor_through_the_real_daemon`, and the Bun VND-014 switch cases cover the Plugins control. Cycle `phase-2-vendor-lifecycle`. | governor-2026-11-13 |
| VND-015 | 상이한 Hook priority 보존 · 다른 Hook이 ARC 변경을 덮으면 사용자에게 경고 | [§5.6, L470](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | AT-PLG-03 | Phase 2 | Complete | Complete | [Items 1-2](closing.md#other-phase-2-rows) pass in `arc-cli --test plugins_cli` `override_warning::override_warning_appears_for_a_later_hook_on_the_same_tool_and_not_otherwise` and `override_warning::install_and_uninstall_keep_the_order_of_the_users_other_hooks`, for Claude Code, Codex and Cursor. The warning names positions only and never prints the other entry. Cycle `phase-2-vendor-lifecycle`. | governor-2026-11-13 |
| VND-016 | 서명·체크섬 패키지 검증 · 악의적 업데이트 차단 | [§5.6, L471](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 2 | Blocked | Blocked | [Item 1](closing.md#other-phase-2-rows) passes in `arc-cli --test plugin_update`: with the codex package installed by built `arcctl plugins install codex` in a fixture Codex profile, a real daemon and a user-pinned trusted-key file, `arcctl plugins update codex --package` verifies the per-file SHA-256 manifest and detached Ed25519 signature beside the package before any write. A tampered file, a wrong checksum, a missing signature, a bad signature, an unknown key and an escaping manifest path are each refused with `UNTRUSTED_ADAPTER` and one `security.denied` row, leaving the installed bytes identical (`refusals::vnd_016_a_tampered_file_is_refused`, `refusals::vnd_016_a_wrong_checksum_is_refused`, `refusals::vnd_016_a_missing_signature_is_refused`, `refusals::vnd_016_a_bad_signature_is_refused`, `refusals::vnd_016_an_unknown_key_is_refused`, `refusals::vnd_016_an_escaping_manifest_path_is_refused`); a correctly signed update installs, an update failing after it has published a file restores the previous bytes, SIGINT or SIGTERM reaching built `arcctl` after it has published the changed skill restores the profile byte for byte, a signal while it waits for the package lock cancels before any write, and a user's own Codex marketplace file keeps its bytes (`apply::vnd_016_a_correctly_signed_update_installs_the_new_bytes`, `apply::vnd_016_an_update_failing_after_a_published_file_restores_the_previous_bytes`, `interrupt::vnd_016_an_interrupted_update_restores_the_previous_bytes`, `interrupt::vnd_016_a_cancel_while_waiting_for_the_package_lock_writes_nothing`, `marketplace::vnd_016_a_user_codex_marketplace_is_restored_byte_for_byte`). Blocked: item 2, a real signed release channel, is EXTERNAL; tests sign with fixed-seed fixture keys. Cycle `phase-2-packages-sdk`. | phase-2-packages-sdk |
| VND-017 | 커뮤니티 플러그인 SDK · 공식 어댑터와 동일 계약 테스트 | [§5.6, L472](ARC_SRS_2026-11-06.md#56-plugin-installupdateuninstall-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 2 | Complete | Complete | [Item 1](closing.md#other-phase-2-rows) passes in `arc-cli --test vendor_packages_b`: a community adapter for a host outside the 11 official vendors, built only with `packages/plugin-sdk`, runs the official adapters' contract cases on the shared `vendor_lane_support` harness through built `arcctl plugins envelope` and a real daemon (`community::vnd_017_community_rewrite_runs_once_under_the_held_permit`, `community::vnd_017_community_duplicate_joins_one_job`, `community::vnd_017_community_switch_off_passes_through`, `community::vnd_017_community_fails_open_when_the_daemon_is_down`, `community::vnd_017_community_install_and_uninstall_round_trip`). Its jobs keep every vendor column NULL, so none is attributed to an official vendor, and it is absent from the catalogue. The SDK types are generated from the Rust types by ts-rs and the arc-ipc unit `plugins::sdk_typescript::sdk_contract_is_current_without_writing` fails on drift. No migration was added. Cycle `phase-2-packages-sdk`. | phase-2-packages-sdk |

### Command Detector

| Requirement ID | SRS declaration | Source | Acceptance-test ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| DET-001 | Bash/zsh에서 직접 명령·파이프·복합문 인식 | [§8.7, L762](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-12 | Phase 0 | Complete | Complete | The [named Bash and zsh managed-shell tests](closing.md#integration-evidence-and-outstanding-boundary) exercise direct, pipeline, compound, mixed and conservative startup cases on both routes with isolated shells and daemon records. | phase-0-closure-2026-11-21 |
| DET-002 | PowerShell/Windows cmd의 명령·인용 처리 | [§8.7, L763](ARC_SRS_2026-11-06.md#87-detector-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 0 | Blocked | Blocked | Both numbered cases, PowerShell and Windows cmd command and quoting, are external: each needs a Windows host. Neither was run, selected or claimed; the row holds no HOST case. See [closing](closing.md#phase-1-entry-assessment). | phase-1-entry-2026-11-22 |
| DET-003 | JS/TS/Python/Rust/Go/Gradle/Swift/.NET/C++ 인식 | [§8.7, L764](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-01 | Phase 2 | Complete | Complete | [All 85 HOST items](closing.md#det-003--tool-family-recognition) have named passing production-path tests through built `arcctl classify` and `arcctl exec`: [Lane A](../../crates/arc-daemon/tests/detector_catalogue_native.rs) (`remaining_cargo_forms_classify_on_both_routes`, `remaining_go_forms_classify_on_both_routes`, `gradle_and_gradlew_forms_classify_on_both_routes`, `maven_forms_classify_on_both_routes`, `detekt_and_ktlint_forms_classify_on_both_routes`, `xcodebuild_swiftlint_and_swiftformat_forms_classify_on_both_routes`, `dotnet_and_msbuild_forms_classify_on_both_routes`), [Lane B](../../crates/arc-daemon/tests/detector_catalogue_graphs.rs) (`c_and_cpp_tool_forms_classify_on_both_routes`, `make_just_and_task_targets_trace_recipe_leaves_on_both_routes`), [Lane C](../../crates/arc-daemon/tests/detector_catalogue_scripts.rs) (`package_runner_shorthands_resolve_through_the_script_resolver`, `js_ts_tool_forms_classify_on_both_routes`, `python_tool_forms_classify_on_both_routes`), each lane's `admission_<class>_waits_for_a_held_permit_then_runs_once`, and the 13 existing forms' exec-route tests plus their [corpus cases](../../crates/arc-daemon/tests/detector_corpus/existing.json) in `detector_corpus::fixture_scope_misclassification_rate_is_zero`. [Integration](closing.md#phase-2-detector-catalogue-integration) repaired `go install` dispatch. No item is EXTERNAL. | phase-2-detector-catalogue-2026-11-26 |
| DET-004 | Build/Test/Lint/Typecheck 구분 | [§8.7, L765](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-01 | Phase 1 | Complete | Complete | [four-class command test](crates/arc-detector/tests/script_resolution.rs#leaf_commands_not_script_names_determine_all_four_classes_and_same_class_chains); [real-tool outputs](apps/desktop/src-tauri/tests/traffic_bun_scripts.rs#registered_bridge_real_tools_outputs); [executed Bun-script receipt](.arc-verify/traffic-bun-scripts/integration.json#/nativeIntegration/checkReceipts/5). [Python grammar fixtures](../../crates/arc-detector/tests/python_tests.rs#python_entrypoints_and_core_selectors_are_test) map both Python reasons only to TEST/HOST_LOCAL/NONE; [native and registered execution/pair evidence](#focused-python-test-acceptance-evidence) reconciles that classification with outcomes and permits. Complete retains its supported-behavior meaning; Python BUILD/LINT/TYPECHECK breadth is not claimed. [Native descriptors](../../crates/arc-daemon/tests/traffic_native_tools/descriptors.rs) map GO_BUILD/SWIFT_BUILD/CMAKE_BUILD to BUILD, GO_TEST/SWIFT_TEST/CTEST to TEST and GO_VET to LINT. [Negotiated validation](../../crates/arc-ipc/tests/native_tools.rs) rejects inconsistent classes/localities/uncertainties; current runtime evidence is scoped in native gates. [Test-performance integration](#test-performance-integration-evidence-2026-11-18) retains this evidence scope; final gates remain pending. | test-performance-2026-11-18 |
| DET-005 | 원격 CI·원격 SSH 제외 | [§8.7, L766](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-02, AT-TRF-04, AT-TRF-12 | Phase 0 | Blocked | Blocked | [Numbered cases](closing.md#det-005--remote-ci-and-ssh-exclusion) have passing HOST evidence; proven remote pod placement and actual Windows WSL placement require their external environments. | phase-0-closure-2026-11-21 |
| DET-006 | gh workflow run` 슬롯 미점유 | [§8.7, L767](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-02 | Phase 0 | Complete | Complete | The [installed-hook held-permit test](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_exec.rs#installed_claude_hook_executes_same_remote_child_with_held_build_permit) records the same offline `gh workflow run build.yml` child as REMOTE_CI with no added queue entry or reservation. This is simulated agent execution, not live vendor or GitHub acceptance. | phase-0-closure-2026-11-21 |
| DET-007 | 검증 불가 명령 자동 차단 금지 | [§8.7, L768](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-11 | Phase 0 | Complete | Complete | The lane runner passed [custom_shell_bypasses_held_build_and_preserves_native_execution_on_fail_open](../../crates/arc-daemon/tests/managed_exec/remote_unknown.rs): UNKNOWN/OBSERVE executes without a local permit, including unavailable classification input and daemon cases; the generic UNKNOWN route bypasses admission. | remote-locality-2026-11-19 |
| DET-008 | 명령 분석 과정에서 실제 빌드를 실행하지 않음 | [§8.7, L769](ARC_SRS_2026-11-06.md#87-detector-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 0 | Complete | Complete | [metadata and poison-body test](crates/arc-cli/src/exec/metadata/tests.rs#real_repository_scripts_classify_without_executing_any_script_or_probes); [executed Bun-script receipt](.arc-verify/traffic-bun-scripts/integration.json#/nativeIntegration/checkReceipts/5). The pure [Python recognizer](../../crates/arc-detector/src/python.rs), [poison executable/import fixtures](../../crates/arc-detector/tests/python_tests.rs#python_classification_never_executes_or_imports) and [bounded unresolved fixtures](../../crates/arc-detector/tests/python_tests.rs#unresolved_python_forms_observe_within_budget) add no lookup, tool execution, project metadata read or import. Interpreter readiness probes belong solely to native test fixtures, not classification. The pure [native recognizers](../../crates/arc-detector/src/native/mod.rs) and `native_go/native_swift/native_cmake` poison/budget fixtures perform no tool execution, manifest evaluation or target discovery. Installed-tool probes exist only in real offline acceptance setup, outside classification. | native-tool-families-2026-11-15 |
| DET-009 | Package script 중첩·workspace 분석 | [§8.7, L770](ARC_SRS_2026-11-06.md#87-detector-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | `detector_workspace::workspace_fanout_and_cache_follow_production_paths` checks each member's class and locality in the daemon's negotiated compound and its conservative admission; earlier nested script evidence remains in the closing list. | phase-1-attribution-2026-11-23 |
| DET-010 | Make/Just/Task/Bazel 확장 | [§8.7, L771](ARC_SRS_2026-11-06.md#87-detector-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 2 | Complete | Complete | [All 19 HOST items](closing.md#det-010--makejusttaskbazel-extension) pass in [`detector_catalogue_graphs`](../../crates/arc-daemon/tests/detector_catalogue_graphs.rs): `make_just_and_task_targets_trace_recipe_leaves_on_both_routes` (items 1-10), `graph_refusals_are_unknown_observe_with_existing_reasons` (11-15), `bazel_and_buck2_forms_classify_on_both_routes` (16-19) and `project_file_edits_invalidate_the_cache_and_change_the_result`; every item is also a labelled `detector_corpus` case. Project files are read only through the bounded metadata reader and analysis cache. [Integration](closing.md#phase-2-detector-catalogue-integration) made `arcctl classify` show the exec-route graph refusal reason. No item is EXTERNAL. | phase-2-detector-catalogue-2026-11-26 |
| DET-011 | 로컬 Docker/WSL 감지 | [§8.7, L772](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-03, AT-TRF-04 | Phase 2 | Blocked | Blocked | [HOST cases 1 to 6](closing.md#det-011--local-dockerwsl-detection) pass in [local_container](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_locality/local_container.rs) and [docker_controls](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_locality/docker_controls.rs): `docker build .`, `docker buildx build .` and `act -j build` on a proven local endpoint are BUILD/`LOCAL_CONTAINER` with a BUILD reservation on both routes; remote, mixed-node, missing and conflicting endpoints keep REMOTE_EXEC or UNKNOWN; readers that did not negotiate the location receive HOST_LOCAL, shown for the desktop by three tests joined by one identical record, not one end-to-end test. Cases 1, 2 and 4 to 6 are macOS-only with an injected listener inventory. Case 7, actual WSL LOCAL_VM placement, needs a Windows host with WSL and was not run. | phase-0-locality-desktop-2026-11-22 |
| DET-012 | Managed child runtime process 연계 | [§8.7, L773](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-05 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`: a compiled grandchild that never runs `arcctl` is linked to the managed job through its process group, identity-revalidated, confidence C (Estimated). built `arcctl exec`, a real daemon and an offline compiled process-tree fixture. | phase-1-meter-policy-2026-11-22 |
| DET-013 | Detector Plugin Registry | [§8.7, L774](ARC_SRS_2026-11-06.md#87-detector-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 2 | Complete | Complete | [Items 1-3 HOST](closing.md#det-013--detector-plugin-registry): [registry_contract](../../crates/arc-detector/tests/registry_contract.rs) `every_existing_family_resolves_through_the_registry_unchanged`, `head_lookup_offers_a_core_refusal_to_the_claiming_lane_entry`, `a_registered_entry_classifies_its_tool_without_core_edits`, `no_two_entries_claim_the_same_head_and_key` and `an_unregistered_tool_is_unknown_observe`; production route `detector_catalogue_native::seam_registry_go_forms_classify_on_the_production_route` and corpus case `det003-78-googletest-binary`. Existing families keep their frozen recognizers in original order; lane families are looked up through the registry table, as item 1 states exactly. No item is EXTERNAL. | phase-2-detector-catalogue-2026-11-26 |
| DET-014 | 프로젝트 단위 분석 캐시 | [§8.7, L775](ARC_SRS_2026-11-06.md#87-detector-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | `detector_workspace::workspace_fanout_and_cache_follow_production_paths` verifies ordinary and diagnostic classification, cache reuse and invalidation on project edits, including database and TMPDIR overrides. | phase-1-attribution-2026-11-23 |
| DET-015 | 오분류율 계측·회귀 테스트 | [§8.7, L776](ARC_SRS_2026-11-06.md#87-detector-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 2 | Complete | Complete | [Items 1-3 HOST](closing.md#det-015--misclassification-measurement-and-regression-tests): [`detector_corpus::fixture_scope_misclassification_rate_is_zero`](../../crates/arc-daemon/tests/detector_corpus.rs) classifies 111 labelled cases (all DET-003 and DET-010 items plus the §8.5 remote cases) through built `arcctl classify` against one real daemon. It reports fixture-scope misclassification 0 / 111 and remote CI or remote execution classified local 0 / 6, with zero stub starts. No case needs a field measurement, so no item is EXTERNAL. | phase-2-detector-catalogue-2026-11-26 |
| DET-016 | 혼합 로컬/원격 단계별 허가 | [§8.7, L777](ARC_SRS_2026-11-06.md#87-detector-요구사항) | AT-TRF-12 | Phase 2 | Complete | Complete | [Numbered cases](closing.md#det-016--stage-by-stage-permits-for-mixed-commands) pass in [closing_exec/stages](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_exec/stages.rs) and [closing_shell/stages](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_shell/stages.rs): exactly `bun test && gh workflow run ci.yml` and `make test && gh workflow run ci.yml` (literal recipe `cargo test`) are admitted stage by stage on both routes; a failing test stage prevents the gh stage; unseparable compounds keep a single MIXED or UNKNOWN/OBSERVE record; classification starts nothing. Only these two compounds are separated. | phase-0-locality-desktop-2026-11-22 |

### Traffic

| Requirement ID | SRS declaration | Source | Acceptance-test ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TRF-001 | 프로젝트·벤더 구분 없는 전역 큐 | [§9.11, L973](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-01, AT-TRF-08 | Phase 1 | Complete | Complete | [Numbered cases](closing.md#remaining-phase-1-inventories) 1 and 2 have named passing tests. Projects: `at_trf_08_project_b_is_granted_after_at_most_one_project_a_job` ([project_fairness](../../crates/arc-daemon/tests/project_fairness.rs)) holds two projects' builds in one queue, and `python_then_cargo_one_test_slot` ([traffic_python_tests](../../crates/arc-daemon/tests/traffic_python_tests.rs)) uses distinct project roots. Vendors: `agent_hooks_claude_first_one_build_slot` and `agent_hooks_cursor_first_one_build_slot` ([traffic_bun_scripts](../../crates/arc-daemon/tests/traffic_bun_scripts.rs)) pass recorded Claude Code and Cursor events through the built hook into one Build slot in both orders. Negotiated scheduling uses known vendor identity, with the cycle-38 mixed-attribution exception recorded under TRF-013. The Codex adapter is covered separately by AT-TRF-01. No live vendor session ran. | phase-1-entry-2026-11-22 |
| TRF-002 | Build/Test/Lint/Typecheck window 각각 관리 | [§9.11, L974](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-01 | Phase 1 | Complete | Complete | [four-window policy test](crates/arc-traffic/tests/script_policy.rs#all_script_classes_use_their_existing_or_distinct_windows); [paired native typechecks](apps/desktop/src-tauri/tests/traffic_bun_scripts.rs#registered_bridge_two_typechecks_one_typecheck_slot); [both BUILD orders passed](.arc-verify/traffic-bun-scripts/integration.json#/nativeAcceptance/buildBothArrivalOrdersPassed); [executed Bun-script receipt](.arc-verify/traffic-bun-scripts/integration.json#/nativeIntegration/checkReceipts/5). The [four Python mixed TEST pairs](#focused-python-test-acceptance-evidence) additionally prove that pytest, cargo test and bun test share the existing one-slot TEST window; spare CPU/memory distinguishes a class-window wait from the separate global-budget case. No Python-specific scheduler/window/writer is introduced; final permits reconcile to zero active. Native tools reuse BUILD/TEST/LINT without a new scheduler or writer. [Class-aware witnesses](../../crates/arc-daemon/tests/traffic_native_tools/witnesses.rs) reconstruct all permit intervals; one class slot plus spare global resources establishes class contention. [Current native evidence](#focused-native-tool-family-evidence) retains actual gate failures rather than substituting isolated receipts. The [agent-event BUILD fixtures](../../crates/arc-daemon/tests/traffic_bun_scripts/agent_hooks.rs) additionally observed high-water one and zero second starts before release; registered-bridge execution remains runner-owned. [Test-performance integration](#test-performance-integration-evidence-2026-11-18) retains this evidence scope; final gates remain pending. | test-performance-2026-11-18 |
| TRF-003 | 글로벌 CPU·메모리 예산과 클래스별 예약 연결 | [§9.11, L975](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-03 | Phase 1 | Complete | Complete | [global resource policy test](crates/arc-traffic/tests/script_policy.rs#typecheck_window_is_independent_but_cpu_and_memory_are_global); [native CPU contention](apps/desktop/src-tauri/tests/traffic_bun_scripts.rs#registered_bridge_mixed_cpu_budget); [native memory contention](apps/desktop/src-tauri/tests/traffic_bun_scripts.rs#registered_bridge_mixed_memory_budget_injected_estimate); [executed workspace receipt](.arc-verify/traffic-bun-scripts/integration.json#/nativeIntegration/checkReceipts/5); supported mixed classes queue on shared CPU/memory reservation sums and release once, with SQLite/CLI/registered-bridge agreement. Memory isolation explicitly injects a 3758096384-byte estimate; estimates remain distinct from observed memory use. The daemon defaults to 2000 millicores and 4 GiB; `ARC_TRAFFIC_CPU_BUDGET_MILLIS` can change the CPU budget at startup, while class windows and memory budget remain fixed in this slice. | traffic-bun-scripts-2026-11-14 |
| TRF-004 | Permit DB 트랜잭션·중복 방지 | [§9.11, L976](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-01, AT-TRF-09 | Phase 1 | Complete | Complete | [GV-N07](.arc-verify/governor/integration.json#/nativeAcceptance/cases/6); [GV-N09](.arc-verify/governor/integration.json#/nativeAcceptance/cases/8); [GV-N11](.arc-verify/governor/integration.json#/nativeAcceptance/cases/10); [storage/transaction checks](.arc-verify/governor/integration.json#/task8/checks/storage-integration); transactional reservations, stable duplicate handling and one-shot release accounting pass. Cycle 22 frozen publication/control-fence tests retain exclusion, setter ordering, generation retirement and exactly-once permit release. [Timing treatments](../../.arc-verify/cycle-22/contract.md#timing-inventory); repaired AV integration passed. Final gate evidence: [gates](../../.arc-verify/cycle-22/gates.json); independent review: [qa](../../.arc-verify/cycle-22/qa.json). | cycle22-amendment15 |
| TRF-005 | Managed Job stdout/stderr/exit code 보존 | [§9.11, L977](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-07 | Phase 1 | Complete | Complete | [105 CLI checks](.arc-verify/governor/integration.json#/task8/checks/cli-compatibility); [synchronized observations](.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence); cycle 22's [gates](../../.arc-verify/cycle-22/gates.json) and [QA](../../.arc-verify/cycle-22/qa.json) retain their historical stream/exit/signal and holder-cleanup scope. Python [native execution semantics](../../crates/arc-daemon/tests/traffic_python_tests.rs#native_python_execution_semantics), [registered semantics](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#registered_python_execution_semantics) and [lifecycle/signals](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#registered_python_lifecycle_and_compatibility) compare direct/wrapped real pytest/unittest success, failure, exits 0/1/17, exact streams/stdin, cwd/environment, original executable/argv, module imports and venv behavior. SIGTERM and pytest SIGINT retain native outcomes; [focused receipts](#focused-python-test-acceptance-evidence) establish one execution and permit release. The Go, SwiftPM and CMake/CTest [native acceptance](../../crates/arc-daemon/tests/traffic_native_tools.rs) and [registered callback](../../apps/desktop/src-tauri/tests/traffic_native_tools.rs) contain direct/wrapped comparisons; real SwiftPM controlled-frame checks passed in the supported runner on input `6d6e57e7ce3fc8259c33470c4c96135ffcc39879198974d23c35f1b2bfd9298c`; deterministic managed forwarding separately checks complete bytes on both channels. Supported native commands preserve absent, empty and caller-supplied `ARC_TRAFFIC_LINEAGE`, with new focused Go environment and nested-admission regressions. Existing deterministic lifecycle/signal/recovery coverage is reused once; current full native evidence belongs to [gates](../../.arc-verify/native-tool-families/gates.json). The [agent-event semantics fixture](../../crates/arc-cli/tests/binary.rs) passed direct-versus-rewritten cwd, controlled environment, stdin, stdout, exact child stderr and exit 17 checks using fixture executables. On the shared stderr stream, it permits only the known complete tracking-unavailable diagnostic in addition to that child message; real vendor behavior remains unverified. [Test-performance integration](#test-performance-integration-evidence-2026-11-18) retains this evidence scope; final gates remain pending. | test-performance-2026-11-18 |
| TRF-006 | 원격 CI Bypass | [§9.11, L978](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-02, AT-TRF-04, AT-TRF-12 | Phase 1 | Complete | Complete | [Numbered cases](closing.md#remaining-phase-1-inventories) 1 to 4 have named passing tests in [managed_exec](../../crates/arc-daemon/tests/managed_exec.rs): `closing_exec::installed_claude_hook_executes_same_remote_child_with_held_build_permit` (REMOTE_CI, no queue entry or reservation while a Build permit is held), `closing_locality::proven_remote_cases_never_classify_local_on_either_route` and `closing_locality::gitlab_explicit_public_endpoint_and_unresolved_controls_on_both_routes` (git push, GitLab and gh queries), and `closing_exec::stages::mixed_bun_stages_via_hook` with `closing_shell::stages::mixed_bun_stages_via_exec` (only the local stage is admitted), and `capture_endpoints::held::selected_remote_buildx_bypasses_held_build_permit_and_runs_once` (a remote Docker builder takes no local permit). This is the finite set already closed under DET-005, AT-TRF-02, AT-TRF-04 and AT-TRF-12, with offline stubs; no live dispatch ran. | phase-1-entry-2026-11-22 |
| TRF-007 | 데몬 충돌 시 fail-open 및 active job 보호 | [§9.11, L979](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-06, AT-TRF-10 | Phase 1 | Complete | Complete | [GV-N14](.arc-verify/governor/integration.json#/nativeAcceptance/cases/13); [105 CLI checks](.arc-verify/governor/integration.json#/task8/checks/cli-compatibility); bounded daemon-outage execution and running-child survival pass. Cycle 22 shared preparation-deadline and native fail-open checks retain true outcomes and exactly-once launch after lost tracking. [Timing treatments](../../.arc-verify/cycle-22/contract.md#timing-inventory); repaired AV integration passed. Final gate evidence: [gates](../../.arc-verify/cycle-22/gates.json); independent review: [qa](../../.arc-verify/cycle-22/qa.json). | cycle22-amendment15 |
| TRF-008 | Wrapper/child 재진입 중복 예약 금지 | [§9.11, L980](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-05 | Phase 1 | Complete | Complete | [105 CLI checks](.arc-verify/governor/integration.json#/task8/checks/cli-compatibility); nested_wrappers_resolve_one_canonical_root_across_scheduled_and_lifecycle_modes passes with one root reservation. Cycle 22 CLI accounting checks retain one canonical root and non-additive nested accounting. [Timing treatments](../../.arc-verify/cycle-22/contract.md#timing-inventory); repaired AV integration passed. Final gate evidence: [gates](../../.arc-verify/cycle-22/gates.json); independent review: [qa](../../.arc-verify/cycle-22/qa.json). | cycle22-amendment15 |
| TRF-009 | Queue/Job 재시작 reconciliation | [§9.11, L981](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-10 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 4 (daemon upgrade) is `traffic_resilience::restart::trf_009_schema_migrating_restart_keeps_the_active_permit_and_running_job`: a RUNNING scheduled build keeps the same ACTIVE permit, PID and start time and one start while the current daemon migrates a database stepped back to schema version 7, and the permit is released once at child exit. Private daemon, built `arcctl exec`, offline stub. Earlier GV-N05, GV-N12 and cycle 22 evidence remains historical. | phase-1-resilience-2026-11-22 |
| TRF-010 | 사용자 foreground 작업 우선 | [§9.11, L982](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: `project_fairness::phase1_fairness::trf_013_item_3_verified_foreground` and `trf_013_unknown_signal_barrier_before_foreground_other_project_turn`; item 2: `policy_foreground::priority::foreground_priority_off_gives_the_foreground_job_its_fair_turn_and_on_restores_the_preference` and `policy_foreground::priority::an_unverified_signal_never_jumps_the_queue_with_the_switch_on_or_off`. Remaining: 3 (EXTERNAL: a real interactive user workload). | phase-4-learning-foreground |
| TRF-011 | 가용 메모리/압박에 따른 동적 window | [§9.11, L983](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-POL-01, AT-POL-02 | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-4-self-tuning-and-polish) item 1: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`; item 2: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0` (`traffic.adaptive` OFF) and `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window` (`learning.enabled` OFF); item 3: `arc-desktop` `memory_pressure::native_launch_races::reserved_before_critical_is_held_without_target_execution_then_runs_once_after_recovery`. Remaining: 4 (EXTERNAL: real OS memory-pressure transitions). | phase-4-self-tuning |
| TRF-012 | 디스크 I/O 압박 기반 새 job 대기 | [§9.11, L984](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: `admission_resources::trf012_new_build_and_test_wait_under_high_disk_io_and_resume_when_it_drops` and `admission_resources::trf012_trf017_a_held_job_never_stalls_unrelated_jobs_queued_behind_it` (built `arcctl exec`, real daemon; only the disk I/O rate is injected), with `arc-platform` `macos::disk_io::tests::iokit_disk_io_counters_are_monotonic_across_two_reads_on_this_host`. Remaining: 2 (EXTERNAL: disk I/O pressure raised by a real workload on the OS). | phase-4-traffic-polish |
| TRF-013 | starvation 제한과 fair queuing | [§9.11, L985](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-08 | Phase 1 | Complete | Complete | [Numbered cases](closing.md#cycle-38-recovery-current-check): the post-ruling runner passed `trf_013_item_2_vendor_bound`, `trf_013_item_3_verified_foreground`, `trf_013_item_4_aging`, `trf_013_item_5_backfill` and the mixed-attribution and unknown-signal controls. A later runner passed its gates on its tested input; this delivery needs validation. | phase-1-fairness-savings-2026-11-25 |
| TRF-014 | 시작률 제한과 버스트 처리 | [§9.11, L986](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) items 1-3 pass in `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit` and `long_lease::trf_019_watch_beyond_the_burst_is_queued_then_granted_and_a_cancelled_start_never_runs`, with `arc-traffic` `start_rate::tests::the_bucket_holds_after_its_burst_and_refills_at_its_rate`. | phase-4-self-tuning |
| TRF-015 | Job 일정/실행 이력 및 결정 이유 | [§9.11, L987](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-TRF-01, AT-TRF-08 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 3 is `traffic_policy::trf_015_job_diagnostics_reads_every_decision_in_order_and_schedule` (every recorded decision in order, queue position, `Expected schedule: unknown` when not derivable) with `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit` (a start-rate hold's token time). built `arcctl` and a real daemon with offline stubs. | phase-1-meter-policy-2026-11-22 |
| TRF-016 | 실행 중 자원 과소 예측 시 신규 job 차단 | [§9.11, L988](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | AT-POL-01, AT-POL-02 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-3 pass in `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `safety`: reservation raised to the measured RSS and audited, a new Lint waits on `memory_budget`, the job is never signalled). | phase-4-self-tuning |
| TRF-017 | 포트/테스트 DB/에뮬레이터 충돌 감지 | [§9.11, L989](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) items 1-3: `admission_resources::trf017_port_database_and_simulator_collisions_wait_redacted_and_are_granted_once_on_release` (port, credentialed test database and simulator; `wait/resource_conflict` with a redacted key; granted and started once on release), `admission_resources::trf017_distinct_claims_run_concurrently_and_non_port_flags_or_build_urls_never_wait` and `admission_resources::trf012_trf017_a_held_job_never_stalls_unrelated_jobs_queued_behind_it`, with the `arc-detector` `claims::tests::…` extractor tests. | phase-4-traffic-polish |
| TRF-018 | 손실 없는 cancellation, interactive signals | [§9.11, L990](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | [GV-N11](.arc-verify/governor/integration.json#/nativeAcceptance/cases/10); [105 CLI checks](.arc-verify/governor/integration.json#/task8/checks/cli-compatibility); queued/converted cancellation, late terminal writes and native stop/continue/signal forwarding pass. Cycle 22 acknowledged REGISTER/CLAIM cancellation uses real SIGTERM and produces the native no-child diagnostic; stopped-target unwind cleanup and stop/continue behavior pass. Current signal regressions (14) retain native exit/signal/peer checks; an injected event clock is sampled once after the consuming native wait, replacing the former host freshness bound with terminal timestamp attribution/order. [Timing treatments](../../.arc-verify/cycle-22/contract.md#timing-inventory); repaired AV integration passed. Final gate evidence: [gates](../../.arc-verify/cycle-22/gates.json); independent review: [qa](../../.arc-verify/cycle-22/qa.json). | cycle22-amendment15 |
| TRF-019 | Watch/Dev Server 별도 장기 lease | [§9.11, L991](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 2 | Complete | Complete | [Items 1-15](closing.md#trf-019--watch-and-dev-server-long-lease) pass in [long_lease](../../crates/arc-daemon/tests/long_lease.rs) through built `arcctl` and the installed hook against a real daemon, with offline stubs (`trf_019_every_listed_form_classifies_and_runs_once_under_a_released_long_lease`, `trf_019_build_is_granted_beside_a_held_dev_server_lease_through_arcctl_exec`, `trf_019_build_is_granted_beside_a_held_dev_server_lease_through_the_installed_hook`, `trf_019_watch_beyond_the_burst_is_queued_then_granted_and_a_cancelled_start_never_runs`, `trf_019_desktop_and_earlier_readers_receive_unknown_and_the_long_lease_read_is_exact`, `seam_protocol_1_projection_of_dev_server_and_watch_is_unknown`), and in the arc-detector `long_running` and arc-ipc `traffic::long_lease` unit tests. A BUILD is granted under a Build window of 1 while a DEV_SERVER lease is held. A WATCH start beyond the burst is QUEUED with its `start_rate` reason and is later granted. Older readers and the desktop receive UNKNOWN. Item 16 is EXTERNAL. | phase-2-vendor-catalogue-2026-11-26 |
| TRF-020 | 안전한 동일 Job coalescing | [§9.11, L992](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `job_identity::joiner_replays_the_twins_stdout_stderr_and_exit_status`, `job_identity::joiner_starts_no_child_takes_no_permit_and_adds_no_learning_sample`, `job_identity::joiner_falls_back_once_when_the_source_tree_changed`, `job_identity::joiner_falls_back_once_when_the_twins_spool_overflowed`, `job_identity::a_stdin_pipe_job_is_never_coalesced`, `job_identity::a_tree_changed_fallback_never_supersedes_a_check_queued_for_the_current_tree` and `job_identity::an_interrupted_joiner_releases_its_link_and_the_twins_spool` (built `arcctl exec`, real daemon, fixture git repository). | phase-4-traffic-polish |
| TRF-021 | 코드 변경으로 무효화된 대기 검증 취소 | [§9.11, L993](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `job_identity::a_queued_check_is_superseded_by_a_newer_source_tree`, `job_identity::a_running_check_is_never_superseded` and `job_identity::a_queued_build_job_is_never_superseded`. | phase-4-traffic-polish |
| TRF-022 | 작업별 예상 완료시간에 따른 backfill | [§9.11, L994](ARC_SRS_2026-11-06.md#911-traffic-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `policy_foreground::backfill::a_short_job_is_backfilled_only_when_its_expected_completion_fits_before_the_waiting_start` (a confident learned P95 that fits before the waiting Build's earliest start is admitted with `expected_time_backfill` and both times; a fitting static 1 h estimate waits on its basis; after the Test ends, a confident learned Lint whose P95 ends after the Build's new earliest start waits with `estimate_basis` `learned` and completion after start, so removing either the fit or the basis rule fails the test), with `arc-policy` `learning::backfill::tests::the_learned_p95_is_used_only_when_confident_and_otherwise_the_static_estimate` and `learning::backfill::tests::the_earliest_start_follows_the_running_jobs_expected_completions`. | phase-4-learning-foreground |

### Meter

| Requirement ID | SRS declaration | Source | Acceptance-test ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| MTR-001 | Host CPU/RAM/Disk pressure 실시간 계측 | [§10.9, L1115](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | Cases 1 and 2 retain their named tests in the [closing list](closing.md#remaining-phase-1-inventories). Item 3: `meter_readings::mtr_001_disk_pressure_during_real_write_workload` compares real writes and published daemon samples with independent statfs readings; the observed judgment was Normal. | phase-1-hook-disk-writer-2026-11-24 |
| MTR-002 | Managed Job의 PID/group 귀속 | [§10.9, L1116](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | AT-TRF-10 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`: an unwaited grandchild in the job's process group is sampled under the job from the recorded child identity across at least two Meter passes, each process revalidated by PID, start token and boot identity (confidence C, root A); an outside process and a recycled identity are never attributed. built `arcctl exec`, a real daemon and an offline compiled process-tree fixture. | phase-1-meter-policy-2026-11-22 |
| MTR-003 | Job별 CPU time·duration·exit status | [§10.9, L1117](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | AT-TRF-07, AT-MTR-01 | Phase 1 | Blocked | Blocked | HOST cases 1 and 2 of the [closing list](closing.md#remaining-phase-1-inventories) have named passing tests; case 2 is `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`: `arcctl meter summary --job --json` `process_tree.cpu_core_seconds` (basis `tree_samples`) is the waited rusage plus the unwaited grandchild's sampled CPU and exceeds the waited total. built `arcctl exec`, a real daemon and an offline compiled process-tree fixture. Case 3, other platforms, is external and was not run or claimed. | phase-1-meter-policy-2026-11-22 |
| MTR-004 | 벤더/프로젝트별 집계 | [§10.9, L1118](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs`. Jobs from the installed hook with recorded Claude Code and Cursor payloads, built `arcctl` and a real daemon with offline stubs, plus a direct `arcctl exec` job and a gh REMOTE_CI job in two projects; `arcctl meter summary --by vendor` and `--by project --json` equal an independent SQLite recompute. A job without a vendor groups under `none`, not Unattributed. | phase-1-meter-policy-2026-11-22 |
| MTR-005 | Queue wait / running time 분리 | [§10.9, L1119](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | [GV-N04](.arc-verify/governor/integration.json#/nativeAcceptance/cases/3); [synchronized observations](.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence); separate queue_wait and monotonic run_elapsed values agree across SQLite reports, CLI and registered bridge for all six targets. | governor-2026-11-13 |
| MTR-006 | 데몬 자체 오버헤드 계측 | [§10.9, L1120](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | [46 native integration checks](.arc-verify/governor/integration.json#/task8/checks/desktop-native-verified); [actual macOS SystemSource observations](.arc-verify/governor/integration.json#/nativeAcceptance/actualSystemSourceSmoke); production daemon CPU and RSS observations are recorded with sampler identity and timestamps; this is measurement of self cost. | governor-2026-11-13 |
| MTR-007 | Unattributed 별도 집계 | [§10.9, L1121](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | AT-MTR-03 | Phase 1 | Complete | Complete | `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` observes native fixture CPU as Unattributed without a vendor. | phase-1-attribution-2026-11-23 |
| MTR-008 | 원격 Runner 자원 사용량 배제 | [§10.9, L1122](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs`: the gh REMOTE_CI job is counted only under `remote`, CPU `null` with reason `not_metered_locally`, and adds nothing to local totals. | phase-1-meter-policy-2026-11-22 |
| MTR-009 | Process I/O 및 디스크 쓰기량 | [§10.9, L1123](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | AT-MTR-02 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`. Per-process `disk_read_bytes` and cumulative `disk_write_bytes` rows in `resource_samples`, and report sums of each process's last reading: written bytes at least the 4 MiB the fixture wrote, read bytes at least the 4 MiB it read back uncached. built `arcctl exec`, a real daemon and an offline compiled process-tree fixture. | phase-1-meter-policy-2026-11-22 |
| MTR-010 | Worktree/Browser Profile footprint | [§10.9, L1124](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | AT-MTR-02 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-conversation-cache`): item 1 the existing `arc-cli --test sweep_worktrees` `metrics_report_allocated_bytes_apart_from_logical_size_and_count_each_removal_once` (MET-011); item 2 the existing `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` (MET-012); item 3 the existing `arc-daemon --test meter_quality` `meter_quality_footprint_sessions_and_rollups_use_production_paths` (AT-MTR-02). | phase-3-conversation-cache |
| MTR-011 | Hour/Day/Week/Month 그래프 | [§10.9, L1125](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) item 1: `arc-cli` `meter_trends::mtr_011_arcctl_trend_reads_seeded_rollups_for_every_range_with_null_gaps`, `mtr_011_arcctl_trend_aggregates_recent_samples_for_every_range` and `mtr_011_arcctl_trend_combines_rolled_and_raw_buckets`; item 2: `arc-desktop` `registered_commands::phase4_settings::phase4_meter_trend_and_decision_history_through_registered_commands` and `registered_commands::phase4_live_trend::phase4_meter_trend_shows_live_samples_through_registered_command` (live Hour and Day); item 3: `meter.test.ts` "Meter Hour/Day/Week/Month trend (MTR-011)" (two tests). | phase-4-self-tuning |
| MTR-012 | GC 회수 공간 실측 | [§10.9, L1126](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, reclaimed space on a real user workload) remains. Item 1 `arc-cli --test sweep_safety` `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not` (Worktree before/after allocated bytes); item 2 the same test, `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed` (VERIFIED with measured bytes), `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` and `arc-cli --test sweep_caches` `swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept` (reclaimed bytes equal the allocated bytes measured before the delete, also in `gc.reclaimed.allocated_bytes`). | phase-3-conversation-cache |
| MTR-013 | 정책 판단·측정 근거 UI 표시 | [§10.9, L1127](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1, 2 and 4 pass in `dashboard.test.ts` "policy decision explanation (MTR-013)" (four tests, selected-job and Traffic panels, including the fair-turn grant with and without learned evidence) and item 3 in `arc-desktop` `registered_commands::phase4_settings::phase4_meter_trend_and_decision_history_through_registered_commands`. A fair-turn grant under a confident learned estimate records its learned evidence beside `project_fair_turn` and serves it through the decision-history read: `arc-cli --test policy_fair_turn` `a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence` (built `arcctl exec`, real daemon, `arcctl job diagnostics --json`); `arc-storage` `jobs::traffic::tests::project_key::a_fair_turn_grant_keeps_its_learned_evidence_when_recorded_again`. A window regression grant keeps its `fallback_reason`, window change and rejected estimate: `learning::admission::tests::a_window_regression_restores_the_static_reservation_and_window`; a learned budget wait keeps its evidence: `learning::admission::tests::a_budget_wait_under_a_learned_reservation_keeps_its_evidence`; fallback window labels: `dashboard.test.ts` "a recorded class wait in fallback shows the default window and its cause". | phase-4-self-tuning |
| MTR-014 | 샘플 압축·rollup/retention | [§10.9, L1128](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test: `traffic_policy::mtr_014_raw_samples_roll_up_then_delete_and_rows_stay_bounded`. Raw samples seeded older and newer than 72 h before the daemon starts; the daemon's own schedule writes exact minute, hour and day `resource_rollups` sums, deletes the old raw rows in the same transaction and expires a stored Meter record past 90 days. Retention per SRS 14.5: raw 72 h, minute 30 d, hour and day 1 year. | phase-1-meter-policy-2026-11-22 |
| MTR-015 | Accuracy quality flags | [§10.9, L1129](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | AT-MTR-03 | Phase 1 | Complete | Complete | `meter_quality::meter_quality_footprint_sessions_and_rollups_use_production_paths` checks availability and basis for individual and grouped CPU, memory, disk I/O and footprint values. | phase-1-attribution-2026-11-23 |
| MTR-016 | 모델 기반 성능 절약 추정 | [§10.9, L1130](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: `meter_learning_effect::pol_013_mtr_016_arcctl_learning_effect_splits_at_the_activation_and_labels_the_estimate`, `phase4_learning_effect::phase4_learning_effect_commands_serve_core_hours_before_after_and_the_estimate`, `arc-storage` `learning::estimate::tests::mtr_016_estimate_compares_static_l0_with_learned_reservations_and_serves_its_basis`, `meter.test.ts` and `contracts.test.ts` (label `Estimated`, basis, never a measured SavingsReport); the Rust tests read seeded recorded rows. Remaining: 2 (EXTERNAL: a real ON/OFF workload). | phase-4-learning-foreground |
| MTR-017 | CPU core-hours 당 완료 작업 수 | [§10.9, L1131](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `meter_learning_effect::mtr_017_arcctl_core_hours_json_is_exact_on_seeded_completions_and_null_without_core_hours` (exact 1.5 jobs per core-hour on seeded completions; null without core-hours), `phase4_learning_effect::phase4_learning_effect_commands_serve_core_hours_before_after_and_the_estimate`, `arc-storage` `meter_core_hours::tests::mtr_017_counts_completed_jobs_and_divides_by_measured_core_hours_exactly` and `meter_core_hours::tests::mtr_017_zero_or_unknown_core_hours_is_no_data`; the Rust tests read seeded recorded rows. | phase-4-learning-foreground |
| MTR-018 | API/CLI로 JSON 요약 제공 | [§10.9, L1132](ARC_SRS_2026-11-06.md#109-meter-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 3 is `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs`: `arcctl meter summary --by vendor\|project\|period --json` in hour and day buckets over an explicit range. | phase-1-meter-policy-2026-11-22 |

### Policy and learning

| Requirement ID | SRS declaration | Source | Acceptance-test ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| POL-001 | 보수적 초기 정책 | [§11.9, L1253](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | AT-POL-02 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit`: an unconfigured daemon reports 120 starts per minute with a burst of 120 for every class (never more than the class window of one; a start storm bounded to two per second per class), its default per-class CPU and memory estimates and `traffic.start_rate_control` on. | phase-1-meter-policy-2026-11-22 |
| POL-002 | 비용 통계·분위수 모델 | [§11.9, L1254](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | AT-POL-01 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-4 pass in `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`: EWMA fold, P95 reservation, one-sample penalty, key `BUILD\|CARGO\|<digest>\|<os-arch>`) with the `arc-policy` `learning::cost_model` and `learning::signature` unit tests; item 5: `learning_isolation::learning_dependency_closure_has_no_network_tls_or_ml_runtime` and `learning_isolation::learning_modules_use_no_network_process_or_model_calls`. | phase-4-self-tuning |
| POL-003 | OS pressure 기반 admission | [§11.9, L1255](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | AT-POL-02 | Phase 1 | Blocked | Blocked | Blocked on an external condition (owner ruling, 2026-12-08). [GV-N06](.arc-verify/governor/integration.json#/nativeAcceptance/cases/5); [actual macOS SystemSource observations](.arc-verify/governor/integration.json#/nativeAcceptance/actualSystemSourceSmoke); fresh-Critical injection and actual macOS Normal sampling are distinct; no forced native Critical or cross-platform pressure claim. Remaining: [items 2-3](closing.md#remaining-phase-1-inventories) (EXTERNAL: a Critical event raised by the OS itself; pressure sources of other platforms); not run or claimed. | partial-reclassification-2026-12-08 |
| POL-004 | policy decision audit | [§11.9, L1256](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | AT-POL-01, AT-POL-02 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 3 is `traffic_policy::pol_004_every_policy_change_writes_before_and_after_audit`: `policy.set_switch`, `daemon.pause` and `daemon.resume` write one `audit_events` row each with before and after policy enable state, and a daemon started with a changed configuration writes one row covering class windows, per-class estimates, budgets and start-rate settings. Windows and budgets change only at startup; class windows and the memory budget have no setting at this snapshot. No learned value exists at this snapshot and none is claimed. | phase-1-meter-policy-2026-11-22 |
| POL-005 | 동적 window 증감과 히스테리시스 | [§11.9, L1257](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | AT-POL-01 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1, 2, 5 and 6 pass in `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window` (item 1: Warning with swap growth on Build, swap growth alone on Test and lower throughput alone on Typecheck, each one audited step; item 5: ceiling at the L0 bound and the Lint floor assertion at window 1, the §11.6 (b) floor) and items 3-4 in `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`, with `learning::adaptive::tests::hysteresis_confidence_and_bounds_gate_each_single_step`. | phase-4-self-tuning |
| POL-006 | CPU/RAM 예상 비용 모델 | [§11.9, L1258](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | AT-POL-01 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-3 pass in `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `cost_model`: P95 not mean, low confidence keeps the static reservation, audited folds; item 2 also `policy_fair_turn::a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence`, where an untrained signature keeps its static window and reservation while a trained one is backfilled under its own window) and items 4-5 in its phase `safety` (no learned admit under Critical; running jobs never signalled). | phase-4-self-tuning |
| POL-007 | 정책 regression guard | [§11.9, L1259](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | AT-POL-02 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-3 pass in `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0` (`failure_rate_regression` on Lint, `swap_growth_regression` on the Gradle Build, audited, next admission records the fallback). With `CHECK_FULL_L0_GRANTS = true`, each regression's holder and contender are granted `fallback_l0` at the static CPU and memory (Lint 1000 millicores and 1 GiB, Build 2000 millicores and 2 GiB) after a permit-free `class_window` wait; `learning::admission::tests::a_window_regression_restores_the_static_reservation_and_window`. | phase-4-self-tuning |
| POL-008 | foreground priority 학습 | [§11.9, L1260](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `policy_foreground::headroom::the_foreground_headroom_grows_one_step_per_interval_and_never_on_low_confidence` and `policy_foreground::headroom::the_kept_headroom_serves_foreground_work_inside_its_bound_falls_back_on_a_wait_regression_and_freezes_with_learning_off`, with the `arc-policy` `learning::foreground::tests`; the six §11.6 bullets are listed in the closing list. | phase-4-learning-foreground |
| POL-009 | GC 재사용 비용 예측 | [§11.9, L1261](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `policy_exploration::rebuild::pol_009_learned_rebuild_cost_orders_disk_pressure_cleanup_and_never_admits_an_unsafe_candidate`, with `arc-daemon` `sweep::cache::rank::tests::pressure_orders_by_rebuild_cost_then_use_and_otherwise_by_creation` and the `arc-policy` `learning::rebuild_cost::tests`; §11.6 evidence in the closing list. | phase-4-learning-foreground |
| POL-010 | 학습 OFF 시 정적 정책 복귀 | [§11.9, L1262](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | AT-POL-03 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-3 pass in `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (OFF: no statistics or error row, static admission recorded `learning_disabled`; ON resumes on the next completed job); the no-adaptive-window part of item 1: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window` (`learning.enabled` OFF writes no observation and creates or changes no window). | phase-4-self-tuning |
| POL-011 | constrained bandit | [§11.9, L1263](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `policy_exploration::bandit::pol_011_explores_one_seeded_step_inside_the_safe_region_until_the_pol_012_budget_is_spent`, with the `arc-policy` `learning::explore::tests`; §11.6 evidence in the closing list. | phase-4-learning-foreground |
| POL-012 | 탐색 예산·정책 버전 롤백 | [§11.9, L1264](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `policy_exploration::bandit::pol_011_explores_one_seeded_step_inside_the_safe_region_until_the_pol_012_budget_is_spent` (`budget_exhausted`); item 2: `policy_exploration::rollback::pol_012_rollback_restores_the_previous_learned_version_and_pol_014_rescales_it_on_a_smaller_host` (rollback to the previous learned version; with `learning.enabled` OFF `arcctl policy rollback` returns `LEARNING_DISABLED`, exits non-zero and changes no recorded version, window or audit row) and `policy_exploration::rollback::pol_012_rollback_against_an_older_daemon_reports_unsupported_and_changes_nothing`, with `arc-storage` `learning::versions::tests` (including `a_rollback_is_refused_while_learning_is_off_and_changes_nothing`); §11.6 evidence in the closing list. | phase-4-learning-foreground |
| POL-013 | 학습 전후 개선 Dashboard | [§11.9, L1265](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: `meter.test.ts` "the Meter view shows jobs per core-hour, the Estimated subsection apart from the measured Performance line, and the before/after table", served by `meter_learning_effect::pol_013_mtr_016_arcctl_learning_effect_splits_at_the_activation_and_labels_the_estimate` and `phase4_learning_effect::phase4_learning_effect_commands_serve_core_hours_before_after_and_the_estimate`, with `arc-storage` `learning::effect::tests`; the Rust tests read seeded recorded rows. Remaining: 2 (EXTERNAL: an improvement on a real user workload). | phase-4-learning-foreground |
| POL-014 | 여러 기기 아키텍처 특징 고려 (데이터 업로드 없음) | [§11.9, L1266](ARC_SRS_2026-11-06.md#119-self-tuning-기능-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (key includes the OS and architecture); item 2: `policy_exploration::rollback::pol_012_rollback_restores_the_previous_learned_version_and_pol_014_rescales_it_on_a_smaller_host` (OS-read cores and memory; on a smaller profile the window steps down one step per `adaptive_interval_ms`, 3 → 2 → 1, each step one `host_profile_rescaled` row, none inside the interval, never higher), with `arc-policy` `learning::host_profile::tests` (including `a_host_profile_change_moves_one_step_per_interval_toward_its_target`); item 3: `learning_isolation::learning_dependency_closure_has_no_network_tls_or_ml_runtime` and `learning_isolation::learning_modules_use_no_network_process_or_model_calls`. Remaining: 4 (EXTERNAL: a second device of another architecture). | phase-4-learning-foreground |

### Sweeper

| Requirement ID | SRS declaration | Source | Acceptance-test ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| SWP-001 | Agent resource inventory | [§12.13, L1585](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-01 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, resources created by real vendor sessions) remains. Items 1-2 `arc-cli --test sweep_conversations` `inventory::swp_001_one_inventory_lists_every_owned_kind_with_the_deleting_switches_off`: with `sweeper.processes`, `worktrees`, `browsers`, `conversations` and `cache` OFF, one `sweep inventory` read (JSON and text) lists a launch descendant, a Worktree, a browser profile, a conversation record and a cache, each born on its user path against one daemon, and none is removed. | phase-3-conversation-cache |
| SWP-002 | Ownership graph / Lease 연결 | [§12.13, L1586](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-01 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, ownership graph for real vendor session trees) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded` (`launch`/PROVEN birth joined to the session lease); item 2: `second_lease_keeps_an_orphan_while_another_lease_is_active`. | phase-3-owned-resources |
| SWP-003 | 사용 중 세션·프로세스 보호 | [§12.13, L1587](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-01, AT-SWP-02, AT-SWP-18 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real vendor CLI session) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`; item 2: the existing AT-SWP-18 test `arc-cli --test sweep_project` `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate`; item 3: `arc-cli --test sweep_processes` `second_lease_keeps_an_orphan_while_another_lease_is_active`. | phase-3-owned-resources |
| SWP-004 | 소유권 불명 자원 삭제 금지 | [§12.13, L1588](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-01, AT-SWP-06 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_processes` `at_swp_14_recorded_identity_mismatch_is_never_signalled` and `unowned_same_name_process_is_never_signalled`; item 2 `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`; item 3 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`, `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` (reused folder) and `arc-cli --test sweep_processes` `unowned_same_name_process_is_never_signalled` (ATTESTED orphan kept `ownership_unverified`). | phase-3-owned-resources |
| SWP-005 | orphan process 정상 종료→강제 종료 | [§12.13, L1589](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-01 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real vendor CLI child tree) remains. Items 1 and 3: `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`; item 2: `at_swp_01_escalation_survivor_is_reverified_then_force_killed` and `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm` (a recorded UID changed after SIGTERM: no SIGKILL, `identity changed`). | phase-3-owned-resources |
| SWP-006 | PID reuse 방지 | [§12.13, L1590](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-01, AT-SWP-14 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real OS PID reassignment) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_14_recorded_identity_mismatch_is_never_signalled`; item 2: `at_swp_01_escalation_survivor_is_reverified_then_force_killed` (all four identity fields re-verified before SIGKILL), `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm` (a recorded UID changed after SIGTERM: no SIGKILL, `identity changed`) and `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`. | phase-3-owned-resources |
| SWP-007 | Agent-owned browser process/profile GC | [§12.13, L1591](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-04 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real Playwright-launched Chromium profile) remains. Items 1-3: `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed`. | phase-3-owned-resources |
| SWP-008 | 사용자 개인 브라우저 보호 | [§12.13, L1592](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-03 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real running personal Chrome) remains. Items 1-2: `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`. | phase-3-owned-resources |
| SWP-009 | Agent auxiliary Worktree GC | [§12.13, L1593](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-05, AT-SWP-06 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 2 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`; item 3 `younger_than_seven_days_worktree_is_kept` (6 days kept `too recent`, removed at 8 days). | phase-3-owned-resources |
| SWP-010 | Proven disposable dirty Worktree 제거 | [§12.13, L1594](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-05 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`: one uncommitted and two untracked files are no reason to keep it; one `git worktree remove --force`, directory and list entry gone; measured reclaimed allocated bytes, `gc_reason` and the `gc.delete.started`/`gc.delete.completed` audit rows are recorded. | phase-3-owned-resources |
| SWP-011 | Main Worktree 삭제 금지 | [§12.13, L1595](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-07 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`: the ten-year-old main worktree keeps every file byte for byte with each sweeper switch OFF, scan-only ON, the Governor paused and every switch ON, recorded `main worktree`. | phase-3-owned-resources |
| SWP-012 | 삭제 직전 경로/identity 재검증 | [§12.13, L1596](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-04, AT-SWP-05, AT-SWP-09 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`; item 2 `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed` (Worktree) and `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets` and `dead_pid_singleton_lock_is_settled_by_identity_recheck_not_the_lock_alone` (browser identity re-check); item 3 `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`. | phase-3-owned-resources |
| SWP-013 | 모든 삭제 Operation audit | [§12.13, L1597](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-01, AT-SWP-04, AT-SWP-05, AT-SWP-08, AT-SWP-15, AT-SWP-19 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`, `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed`, `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`, `arc-cli --test sweep_safety` `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not` and `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (the conversation row, found by the record's identity, carries its `gc_reason` and every `gc.*` row joins to it); item 2 the existing `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` and `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`; item 3 `arc-cli --test sweep_safety` `met_030_each_protected_skip_counts_once_and_a_proceeding_delete_does_not`, `arc-cli --test sweep_conversations` `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record` and `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`. | phase-3-conversation-cache |
| SWP-014 | 로컬 오래된 conversation GC | [§12.13, L1598](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-08, AT-SWP-12 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-conversation-cache`); only item 4 (EXTERNAL, real vendor conversation storage formats) remains. Item 1 `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (an ended session's PROVEN record past the TTL is deleted; younger it is kept `too recent`), `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record` (a live owner session and a process holding the record keep it) and `guards::swp_014_a_holder_that_opens_the_record_after_revalidation_stops_the_unlink` (a holder that opens the record after revalidation stops the unlink); item 2 `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (HOME loses exactly the record: no archive, export or summary) and `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token` (only the loopback receiver is contacted and the local copies of remote account data are neither changed nor removed); item 3 `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record` (switch OFF: listed `sweeper.conversations off` and kept). The conversation tests assert these protected reasons: `too recent`, `owner session active`, `open file`, `unsupported format`, `not a standalone file` and `sweeper.conversations off`. Conversation GC addresses a record only through macOS volfs (`/.vol/<device>/<inode>`); on a volume without volfs no record is claimed and nothing is deleted. | phase-3-conversation-cache |
| SWP-015 | 재생성 가능한 cache/artifact GC | [§12.13, L1599](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-conversation-cache`): items 1 and 3 `arc-cli --test sweep_caches` `swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept` (measured reclaimed allocated bytes, `gc.*` rows and `gc.reclaimed.allocated_bytes`; a non-rebuildable file, the user's own output and every non-catalogue file keep every byte); item 2 `swp_015_r_012_cache_switch_off_keeps_and_shared_caches_need_their_own_switch`; the master switches `swp_015_master_switches_block_every_delete_and_a_restart_resumes_an_interrupted_one`. | phase-3-conversation-cache |
| SWP-016 | Disk-pressure priority GC | [§12.13, L1600](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, a real low-disk condition on a real volume) remains. Items 1-2 `arc-cli --test sweep_caches` `pressure::swp_016_low_disk_starts_an_early_ranked_pass_and_with_the_switch_off_the_order_is_unchanged`: low free space is simulated by setting the internal threshold above the measured free bytes through `ARC_SWEEP_LIMITS_FILE`; with the switch ON the next tick starts a ranked pass recorded `low disk`, OFF the order is unchanged. | phase-3-conversation-cache |
| SWP-017 | Automatic / Scan-only 스위치 | [§12.13, L1601](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-11, AT-SWP-12 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `scan_only_and_switch_off_record_candidates_and_delete_nothing`, `arc-cli --test sweep_browsers` `scan_only_and_switch_off_record_estimated_candidates_and_delete_nothing` and `arc-cli --test sweep_processes` `scan_only_and_the_switch_off_record_candidates_and_signal_nothing`; item 2 the same three tests (`sweeper.worktrees off`, `sweeper.browsers off`, `sweeper.processes off`) and `arc-cli --test sweep_processes` `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm` (a SIGTERM survivor is not force-killed once `sweeper.processes` is OFF); item 3 `arc-cli --test sweep_worktrees` `seam_worktree_switch_round_trips_with_one_policy_changed_row_per_change`, `arc-cli --test sweep_browsers` `seam_browser_switch_round_trips_with_one_policy_changed_row_per_change` and `arc-cli --test sweep_processes` `seam_process_switch_round_trips_with_one_policy_changed_row_per_change`. | phase-3-owned-resources |
| SWP-018 | 삭제 중 crash reconciliation | [§12.13, L1602](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-10 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real crash or power loss during a real delete) remains. Items 1-2: `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets`. | phase-3-owned-resources |
| SWP-019 | 백그라운드 GC 부하 조절 | [§12.13, L1603](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, impact on a real user workload) remains. Items 1-2 `arc-cli --test sweep_caches` `pressure::swp_019_r_020_background_pass_yields_to_a_queued_foreground_job_and_keeps_its_budget`: each removing background pass reports the kernel-read thread priority of its own disk jobs (`priority` 1, while a foreground `sweep run` reports 0), records a yield and removes nothing while a foreground Traffic job is QUEUED, and its I/O budget stops each pass at the next unit boundary (exactly one removal per pass). | phase-3-conversation-cache |
| SWP-020 | 회수 용량 실측/추정 구분 | [§12.13, L1604](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-05, AT-SWP-11, AT-SWP-15, AT-SWP-17, AT-SWP-19 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-conversation-cache`): items 1-2 `arc-cli --test sweep_safety` `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not` (a measured delete line has no estimate label; expected-size rows end ` · Estimated`); item 3 `docker::swp_020_docker_image_delete_is_an_estimate_and_not_a_measured_reclaim` (the Docker image history line ends ` · Estimated`; the test asserts it contains `estimate`, case-insensitive). | phase-3-conversation-cache |
| SWP-021 | 브라우저 프로필 lock 검사 | [§12.13, L1605](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-04, AT-SWP-13 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, lock behaviour of a real Chromium) remains. Item 1: `arc-cli --test sweep_browsers` `live_singleton_lock_of_an_unowned_browser_keeps_the_profile_locked`; item 2: `dead_pid_singleton_lock_is_settled_by_identity_recheck_not_the_lock_alone`. | phase-3-owned-resources |
| SWP-022 | 공유 참조·파일 열림 검사 | [§12.13, L1606](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-04, AT-SWP-13 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): items 1 and 3 `arc-cli --test sweep_browsers` `at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active`; item 2 `dead_pid_singleton_lock_is_settled_by_identity_recheck_not_the_lock_alone` (`open file`). | phase-3-owned-resources |
| SWP-023 | 사용 빈도/재생성 비용 기반 후보 정렬 | [§12.13, L1607](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_caches` `pressure::swp_023_ranking_follows_rebuild_cost_and_use_and_never_admits_an_unsafe_candidate`: removal order follows rebuild cost, then use frequency, then path; the cheapest candidate held open by another process is not admitted and keeps every byte. | phase-3-conversation-cache |
| SWP-024 | 다중 벤더 동일 자원 owner 병합 | [§12.13, L1608](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-closeout`); only item 3 (EXTERNAL, real multi-vendor sessions sharing one resource) remains. Item 1 `arc-cli --test sweep_owner_merge` `merge::swp_024_item_1_two_vendor_sessions_of_one_profile_are_one_candidate_with_both_owners`: `arcctl launch` sessions of Claude Code and Codex on one browser profile are one `resource_objects` row with two ACTIVE leases and one scan and inventory candidate listing both vendors and sessions. Item 2 `merge::swp_024_item_2_a_merged_profile_is_deleted_only_after_every_owner_ended`: with Codex still active the pass deletes nothing and records a protected skip (`gc.candidate.protected`, no `gc.delete.started`); after Codex ends the next pass deletes it to VERIFIED with a measured reclaim and `gc.delete.*` rows. Proven on the browser-profile identity (macOS). | phase-3-closeout |
| SWP-025 | Container/VM ephemeral artifact cleanup | [§12.13, L1609](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-closeout`); only item 3 (EXTERNAL, a real container engine or VM runtime) remains. Scope: Docker containers and their anonymous volumes created by an ARC-tracked Job on a local context. Item 1 `arc-cli --test sweep_container_artifacts` `cases::swp_025_item_1_arc_created_container_is_removed_with_its_volumes_only_when_allowed`: `arcctl exec -- docker run` adds an ARC-private `--cidfile`, corroborated by `docker inspect` (ATTESTED); listed by `sweep scan` and `sweep inventory` with `origin` `arc_created` and its anonymous volumes; scan-only and `sweeper.docker` OFF delete nothing; then `rm` before each `volume rm`, an Estimated reclaim and `gc.delete.*` rows. Item 2 `cases::swp_025_item_2_containers_not_created_by_arc_are_kept_and_remote_records_nothing`: a same-named container created by another process in the Job window is an INFERRED protected skip with no `rm`, a younger non-ARC container gets no `rm`, and a remote context records nothing. | phase-3-closeout |
| SWP-026 | 사용자 등록 Project Root 복수 관리(추가/삭제/일시정지), 등록 시 범위·영구 삭제 안내 | [§12.13, L1610](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-15, AT-SWP-16, AT-SWP-17 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-7 and 9 pass: `arc-cli --test sweep_project` `registration::swp026_roots_are_registered_paused_and_removed_with_one_notice_and_an_audited_switch`, `registration::swp026_invalid_overlapping_and_unknown_roots_are_refused`; `sweep_project_more` `roots_list::swp026_root_list_reports_each_roots_candidates_protections_and_reclaimed_bytes` and the `negotiation::*` tests; `arc-desktop --test registered_commands` `sweep::sweep_roots_registered_command_adds_lists_pauses_resumes_and_removes_through_the_real_daemon` with the Settings control in `dashboard.test.ts`, including "an add with an uncertain outcome reads the folder list again and shows the daemon's observed state". Remaining EXTERNAL: item 8 (Windows/WSL paths). | phase-3-sweep-foundation |
| SWP-027 | 등록 루트 하위 Git 저장소 주기 스캔(기본 24h, 저우선순위), 비-Git 폴더는 inventory만 | [§12.13, L1611](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-15, AT-SWP-16 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-6 pass through built `arcctl` and a real daemon: `sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` (low priority: every blocking job of the periodic pass reads back the kernel's background state through the `ARC_SWEEP_PRIORITY_FILE` seam), `registration::swp026_roots_are_registered_paused_and_removed_with_one_notice_and_an_audited_switch`; `sweep_project_more` `nested::swp027_nested_repositories_submodules_and_worktrees_count_separately`, `contents::swp027_the_scan_never_reads_file_contents` (named pipes that would block any read), `scan_only::sweeper_scan_only_records_the_candidate_and_estimate_but_deletes_nothing`. | phase-3-sweep-foundation |
| SWP-028 | gitignore된 **알려진 빌드 산출물 경로**가 30일 비활성이면 삭제 (`sweeper.build_artifacts`) | [§12.13, L1612](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-15 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-5 pass: `sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name` and `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`. | phase-3-sweep-foundation |
| SWP-029 | gitignore된 **알려진 의존성 디렉터리**가 90일 비활성이면 삭제 (`sweeper.dependency_dirs`, 기본 OFF) | [§12.13, L1613](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-17 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-5 pass: `sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`. | phase-3-sweep-foundation |
| SWP-030 | 비활성 판정은 트리 내 최신 mtime + 저장소 마지막 Git 활동 + 열린 파일/활성 프로세스 부재를 모두 요구; atime 단독 사용 금지 | [§12.13, L1614](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-15, AT-SWP-17, AT-SWP-18 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-5 and 7 pass: `sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`, `protection::swp030_recent_git_activity_with_a_later_tree_change_keeps_the_candidate`, `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate`, `protection::swp030_a_root_symlink_swapped_after_the_scan_is_never_deleted`, `protection::swp030_restart_refuses_changed_identity_and_finishes_unchanged_identity`, `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`. Remaining EXTERNAL: item 6 (second filesystem: on this host a fixture-owned mount point is refused by `hdiutil attach -mountpoint` and `mount_apfs`, and a `/Volumes` DiskArbitration volume is not writable; commands in the list). | phase-3-sweep-foundation |
| SWP-031 | 카탈로그 밖의 gitignore 파일(`.env`, 로컬 DB, 수정된 가상환경 등) 삭제 금지; monorepo hoisted 의존성은 루트 단위 판정 | [§12.13, L1615](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-15, AT-SWP-16, AT-SWP-17 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-6 pass: `sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` and `sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`, `contents::swp031_a_local_database_inside_a_stale_build_tree_is_never_deleted` (item 2, a database inside a stale tree). | phase-3-sweep-foundation |
| SWP-032 | 로컬 Docker 호환 검사(`docker version`·`system df` 성공, 로컬 엔드포인트)로 `sweeper.docker` 활성/비활성 결정 | [§12.13, L1616](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-19, AT-SWP-20 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-6 pass: `arc-cli --test sweep_docker_cadence` `cadence::swp_032_item_1_the_daemon_checks_at_start_and_again_after_24_hours_without_a_sweep_run`, `cadence::swp_032_a_failing_system_df_makes_docker_unavailable_and_nothing_is_swept`; `sweep_docker` `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable` (API 1.41 is incompatible; the minimum is 1.42), `compat::a_started_daemon_checks_compatibility_without_any_request`; `seam_b`; `registered_commands` `sweep_docker::sweep_docker_status_registered_command_reports_remote_context_and_permission_denied_from_the_stub`. Remaining EXTERNAL: items 7-8 (real Docker Engine; Windows endpoints). | phase-3-sweep-foundation |
| SWP-033 | 30일 미사용 이미지(dangling 및 어떤 컨테이너도 참조하지 않는 태그 이미지)·30일 이상 정지 컨테이너 삭제 | [§12.13, L1617](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-19 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-9 pass: `sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`, `compat::the_call_log_counts_rejected_docker_deletion_aliases`, `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete` (item 7, Compose volume). Remaining EXTERNAL: item 10 (real Docker Engine). | phase-3-sweep-foundation |
| SWP-034 | 90일 미연결 **익명** 볼륨 삭제; 이름 있는 볼륨은 `sweeper.docker_named_volumes`(기본 OFF)에서만 | [§12.13, L1618](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-20 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `sweep_docker` `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete` (an unlabelled 64-hex volume is named); restart `sweep_docker_cadence` `recovery::a_deleting_volume_whose_identity_changed_is_not_deleted_after_restart`. Remaining EXTERNAL: item 4 (real Docker Engine). | phase-3-sweep-foundation |
| SWP-035 | Docker 사용 시각은 컨테이너 생성 이력과 ARC Job 기록으로 추정하며 **추정값**으로 표시(SWP-020) | [§12.13, L1619](ARC_SRS_2026-11-06.md#1213-sweeper-요구사항) | AT-SWP-19 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-4 pass: `sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`; `sweep_docker_jobs` `jobs_exec::swp_035_item_2_local_exec_docker_build_and_run_jobs_keep_the_images_they_used`, `jobs::a_job_window_around_the_engines_tag_time_is_the_image_last_use_shown_in_activity`; `registered_commands` `sweep_docker::sweep_history_registered_command_labels_docker_entries_estimated_after_a_stub_docker_pass`. | phase-3-sweep-foundation |

### Safety invariants

| Requirement ID | SRS declaration | Source | Acceptance-test ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| SAFE-001 |  | [§17.3, L2363](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-01, AT-SWP-14 | Phase 0 | Complete | Complete | [Both numbered HOST cases](closing.md#safe-001--unknown-ownership-is-never-reaped) pass in [reaper_safety](../../crates/arc-daemon/tests/managed_exec/reaper_safety.rs): `managed_route_tracks_owned_child`, `owned_inactive_child_reclaimed_and_recorded` and `protected_candidates_receive_no_signal` use the built CLI, a daemon and a real child. Unknown ownership is recorded BLOCKED/UNKNOWN_OWNERSHIP and that child exits by its own code. The Reaper cases drive the Reaper fixture daemon (production startup with an injected clock, pass trigger and faults), not the resident daemon's interval. AT-SWP-01 and AT-SWP-14 keep their own Pending scope. | phase-0-reaper-safety-2026-11-21 |
| SAFE-002 |  | [§17.3, L2364](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-01, AT-SWP-02, AT-SWP-13, AT-SWP-18 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real vendor session kept alive through a sweep) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated` and `inert_pass_zero_candidates_make_no_wrapper_round_trip` (an open session's agent and tool child are never signalled), `arc-cli --test sweep_browsers` `at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active` (a live session's browser keeps its profile); item 2: `at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active`; item 3: the existing AT-SWP-18 test `arc-cli --test sweep_project` `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate`. | phase-3-owned-resources |
| SAFE-003 |  | [§17.3, L2365](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-03 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real personal Chrome profile) remains. Items 1-2: `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`. | phase-3-owned-resources |
| SAFE-004 |  | [§17.3, L2366](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-05, AT-SWP-07 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`; item 2 `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows` (main worktree `src/` and `README.md` unchanged after the dirty Worktree is removed). | phase-3-owned-resources |
| SAFE-005 |  | [§17.3, L2367](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-05, AT-SWP-06, AT-SWP-16 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`; item 2 `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 3 the existing AT-SWP-16 test `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`. | phase-3-owned-resources |
| SAFE-006 |  | [§17.3, L2368](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-04, AT-SWP-05, AT-SWP-09, AT-SWP-10, AT-SWP-15 | Phase 3 | Blocked | Blocked | Blocked on an external condition (owner ruling, 2026-12-08): [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`); item 4 has a test for its symlink half only. Item 1: `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`; item 2: `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`; item 3: `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets`. Item 4: the existing `arc-cli --test sweep_project` `protection::swp030_a_root_symlink_swapped_after_the_scan_is_never_deleted` refuses a project root replaced by a symlink after the claim; a project candidate on another filesystem has no production-path test on this host (same prerequisite as SWP-030 item 6: the test user cannot mount a volume at a fixture-owned directory), so the daemon's same-`st_dev` check rests on `arc-daemon` unit tests only. Remaining: the other-filesystem half of item 4 (EXTERNAL); not run or claimed. | partial-reclassification-2026-12-08 |
| SAFE-007 |  | [§17.3, L2369](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 0 | Blocked | Blocked | [HOST case 1](closing.md#safe-007--current-user-job-and-socket-ownership) passes in [current_user_ownership](../../crates/arc-daemon/tests/managed_exec/current_user_ownership.rs): `built_cli_current_user_socket_and_job_ownership` and `forged_or_mismatched_job_identity_is_rejected` use the built CLI and the real daemon as this host's current user. Case 2, another authenticated account's files and processes, needs a real second account and was not run; no synthetic identity stands in for it. | phase-0-reaper-safety-2026-11-21 |
| SAFE-008 |  | [§17.3, L2370](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-TRF-02, AT-TRF-04, AT-SWP-20 | Phase 0 | Blocked | Blocked | [Numbered HOST cases](closing.md#safe-008--remote-work-is-not-forcibly-scheduled-locally) pass; genuine remote pod placement requires a live cluster. AT-SWP-20 retains its independent full scope. | phase-0-closure-2026-11-21 |
| SAFE-009 |  | [§17.3, L2371](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-08, AT-SWP-21 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, the live telemetry endpoint) remains. Items 1-2 `arc-cli --test sweep_conversations` `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token`: with telemetry ON, every captured head and body passes the AT-SWP-21 check and carries none of the planted conversation, cookie and token markers, and the database and logs hold none of them; item 1 also `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (no conversation text or raw session id in the database, WAL or logs). | phase-3-conversation-cache |
| SAFE-010 |  | [§17.3, L2372](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_safety` `safe_010_safe_012_crashing_or_hanging_git_fails_the_delete_and_a_retry_rechecks` (the validator's `git` crashes, then hangs past `tool_timeout_ms`: FAILED with `VALIDATOR_TOOL_CRASHED`/`VALIDATOR_TOOL_TIMEOUT`, the Worktree kept); item 2 `safe_010_unreadable_state_and_missing_identity_fail_closed` (permission denied gives `VALIDATOR_UNREADABLE`, a missing `.git` marker `VALIDATOR_IDENTITY_MISSING`; both FAILED, every byte kept). Scope: only the Worktree delete runs the full `safety::validate` path (identity, `.git` marker, a bounded `git worktree list`, process activity); the browser, project, Docker, process, conversation and cache deletes record a per-attempt revalidation on their own existing checks. | phase-3-conversation-cache |
| SAFE-011 |  | [§17.3, L2373](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-TRF-06, AT-TRF-11 | Phase 0 | Complete | Complete | [GV-N14](.arc-verify/governor/integration.json#/nativeAcceptance/cases/13); [105 CLI checks](.arc-verify/governor/integration.json#/task8/checks/cli-compatibility); bounded daemon-outage fail-open executes the owned target once and preserves command semantics. | governor-2026-11-13 |
| SAFE-012 |  | [§17.3, L2374](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-09, AT-SWP-10 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_safety` `safe_010_safe_012_crashing_or_hanging_git_fails_the_delete_and_a_retry_rechecks` (each attempt writes its own numbered `gc.candidate.revalidated` record on current state); item 2 `nfr_026_same_state_same_decision_and_a_changed_identity_cancels` (a swapped directory flips the decision to `cancel`, `path changed`); item 3 `safe_012_restart_retry_reexamines_the_transaction_and_file_state` (after a restart the unchanged row records a `resumed` `proceed`, the swapped one is never touched). A validator failure is retried on the next pass without the delete backoff and still counts toward the attempt cap. | phase-3-conversation-cache |
| SAFE-013 |  | [§17.3, L2375](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#safe-013--global-off-stops-new-destructive-gc-l2375) Items 1-2 pass through a real daemon: `arc-daemon --test sweep_global_off` `global_off_blocks_project_and_docker_starts` (OFF committed before a new pass and at observed barriers before a fresh or resumed Project unlink, Docker removal and BuildKit prune: fixture files unchanged, zero destructive stub calls; ON lets the next passes delete and prune) and `arc-daemon --test managed_exec` `reaper_global_off::global_off_blocks_reaper_signals_and_pending_escalation` (zero new TERM or pending KILL requests to the `arcctl exec` wrapper while OFF; ON sends and confirms them). | phase-3-headless-sweeper |
| SAFE-014 |  | [§17.3, L2376](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-01, AT-SWP-02, AT-SWP-14 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`; item 2 `at_swp_02_older_version_process_on_an_open_session_is_not_terminated` (older version ranked only, `SESSION_ACTIVE`) and `unowned_same_name_process_is_never_signalled`; item 3 `at_swp_14_recorded_identity_mismatch_is_never_signalled`. | phase-3-owned-resources |
| SAFE-015 |  | [§17.3, L2377](ARC_SRS_2026-11-06.md#173-파일-삭제-안전-규칙) | AT-SWP-08 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (HOME loses exactly the record; no archive or restore file); item 2 `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (`sweep history` text and `--json` and the `sweep run` output contain neither `undo` nor `restore`) and `apps/desktop/tests/lifecycle.test.ts` via `fixtures/telemetry-startup-cases.ts` "first launch presents the usage-statistics panel before navigation, OFF commits once through sweep_switch_set, and relaunch skips it" (the scope notice lists chat histories and rebuildable caches with no number and no Undo or restore wording). | phase-3-conversation-cache |

### Nonfunctional requirements

| Requirement ID | SRS declaration | Source | Acceptance-test ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| NFR-001 | Daemon idle CPU · 일반 워크로드에서 장기 평균 **0.5% 미만 목표** | [§18, L2425](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 0 | Complete | Complete | [nfr_001_idle_daemon_cpu_below_half_percent_of_one_core](../../crates/arc-daemon/tests/phase0_targets.rs) asserts that the idle real daemon consumed less than 0.5% of one core, from OS user plus system CPU time over a window holding at least one idle Meter tick. Measured in this cycle: 0.021% (6.29 ms of CPU in a 30.0 s window after a 3 s settle, 2 idle Meter ticks at the 15 s cadence); one macOS host, fixture workload, debug build. The window is 30 s, not a field long-run average. See [closing](closing.md#phase-1-entry-assessment). | phase-1-entry-2026-11-22 |
| NFR-002 | Daemon idle RSS · **50 MB 미만 목표** (플랫폼별 측정) | [§18, L2426](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 0 | Blocked | Blocked | [native_probe_then_full_100000_attempt_workload](../../crates/arc-daemon/tests/bounded.rs) asserts settled idle RSS below 50 MB on an isolated real daemon. Measured in this cycle: 8.04 MB maximum over 100 samples in a 10 s window after a 5 s settle; one macOS host, fixture workload, debug build. The remaining case is external: the result on each other required platform, not run or claimed. See [closing](closing.md#phase-1-entry-assessment). | phase-1-entry-2026-11-22 |
| NFR-003 | Hook 추가 지연 · 단순 bypass 명령 P95 **50ms 이내 목표** | [§18, L2427](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 0 | Complete | Complete | [nfr_003_installed_hook_bypass_p95_overhead_within_50_ms](../../crates/arc-daemon/tests/phase0_targets.rs) asserts P95(installed hook) minus P95(reference) at most 50 ms over 300 interleaved samples each, with a pass-through `git status` payload; the reference is a no-op started through the same `/bin/sh -c` as the hook. Measured in this cycle: hook P95 10.34 ms absolute, reference P95 7.96 ms, difference 2.39 ms; against a bare no-op spawn (P95 1.89 ms) the difference is 8.45 ms. One macOS host, fixture workload, debug build. See [closing](closing.md#phase-1-entry-assessment). | phase-1-entry-2026-11-22 |
| NFR-004 | IPC 왕복 · 로컬 작은 메시지 P95 **20ms 이내 목표** | [§18, L2428](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 0 | Complete | Complete | [native_probe_then_full_100000_attempt_workload](../../crates/arc-daemon/tests/bounded.rs) asserts P95 at most 20 ms over 10,000 small exchanges after 200 warm-up exchanges on an isolated real daemon. Measured in this cycle: P95 0.080 ms (P50 0.066 ms, maximum 0.246 ms); one macOS host, fixture workload, debug build. See [closing](closing.md#phase-1-entry-assessment). | phase-1-entry-2026-11-22 |
| NFR-005 | Job Classifier 지연 · 캐시된 일반 명령 P95 **50ms 이내 목표** | [§18, L2429](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 0 | Complete | Complete | [nfr_005_cached_ordinary_classification_p95_within_50_ms](../../crates/arc-daemon/tests/phase0_targets.rs) asserts nearest-rank P95 at most 50 ms over 1,000 classification round trips of `cargo build` per request form after 200 warm-up, on one connection to the real daemon, after three untimed built `arcctl classify` runs. Measured in this cycle: P95 0.094 ms (`job.classify`) and 0.124 ms (`job.classify.locality.v1`); one macOS host, fixture workload, debug build. See [closing](closing.md#phase-1-entry-assessment). | phase-1-entry-2026-11-22 |
| NFR-006 | UI interactive update · 실제 샘플 수신 후 사용자 체감 지연 최소화 | [§18, L2430](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: the existing Governor desktop interaction checks; item 2: `phase4_sample_delay::nfr_006_registered_meter_snapshot_records_a_finite_sample_to_bridge_delay` (registered `meter_snapshot` against a real daemon: `received_at_ms` and the monotonic sample-to-bridge `age_ms`, measured on the task fixture) and `meter.test.ts` "Meter display delay (ui.sample_to_render_ms)" (exact receipt-to-render delay from an injected clock). Remaining: 3 (EXTERNAL: user-perceived latency). | phase-4-closeout |
| NFR-007 | 원격 CI 제외 정확도 · 공식 트리거/remote fixtures의 **false local classification 0** | [§18, L2431](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-TRF-02, AT-TRF-04 | Phase 0 | Blocked | Blocked | [Finite remote cases](#phase-0-closure-integration-evidence) have zero false-local on both routes; proven remote pod placement requires a live cluster. | phase-0-closure-2026-11-21 |
| NFR-008 | GC 잘못된 삭제 · 개인 브라우저/활성 세션/주 Worktree 사고 **0** | [§18, L2432](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-SWP-02, AT-SWP-03, AT-SWP-07, AT-SWP-18 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-closeout`); only item 2 (EXTERNAL, zero incidents over a real multi-user usage period) remains. Item 1 `arc-cli --test sweep_safety_suite` `nfr_008_g_06_safety_acceptances_together_delete_only_their_decoys`: one HOME and one real daemon, every switch ON and scan-only OFF; the AT-SWP-02, 03, 07 and 18 protected objects survive by identity or byte for byte next to deleted decoys, and the wrong-deletion count from `gc.delete.started` rows is 0. | phase-3-closeout |
| NFR-009 | Permit 일관성 · 중복/유실 permit **0** (무작위 장애 테스트) | [§18, L2433](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-TRF-05, AT-TRF-09 | Phase 1 | Complete | Complete | Both HOST cases of the [closing list](closing.md#remaining-phase-1-inventories) have named passing tests; the randomized case is `traffic_resilience::faults::nfr_009_seeded_fault_interleavings_never_duplicate_or_lose_a_permit`: seeds 1, 3, 5 and 7, six fault kinds (retried request, lost reply, wrapper killed queued or running, failed spawn, daemon kill and restart) over BUILD, TEST and LINT, with window, single-permit, release, live-owner, single-start and final-zero invariants read from SQLite after every step. Fixed seeds; not a long-run soak. | phase-1-resilience-2026-11-22 |
| NFR-010 | 데이터 일관성 · 강제 종료 이후 DB integrity check 통과 | [§18, L2434](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-SWP-10 | Phase 0 | Complete | Complete | [Both numbered HOST cases](closing.md#nfr-010--database-integrity-after-forced-termination) pass in [crash_recovery](../../crates/arc-daemon/tests/managed_exec/crash_recovery.rs): `forced_daemon_death_before_commit_rolls_back_and_integrity_ok` and `forced_daemon_death_after_commit_survives_and_integrity_ok` SIGKILL the owned recovery fixture daemon while its real SQLite writer is held on either side of a lifecycle-start COMMIT, restart it on the same WAL database and read `ok` from the daemon's doctor report and from `PRAGMA integrity_check`; committed jobs survive and the uncommitted one is absent. AT-SWP-10's browser-GC crash scenario is not demonstrated and stays Pending. | phase-0-reaper-safety-2026-11-21 |
| NFR-011 | Desktop 리소스 · 창 닫힌 상태에서 WebView/렌더링 작업 최소화 | [§18, L2435](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-GUI-01 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: the existing Governor desktop checks; item 2: `tray_resources::measure::built_desktop_starts_tray_only_with_zero_webview_windows_and_measured_rss` (built desktop binary, tray-only, 0 webview windows through its production diagnostic file, `desktop.tray.rss_bytes` measured through `arc-platform` with no bound) and `lifecycle_support::window::lazy_window_is_created_on_open_destroyed_on_close_and_reopened_as_one` (headless: zero windows at startup and one on open; the test itself delivers the Destroyed event and the code-None exit request, and its `no_bridge_read` check cannot fail on the mock runtime, so it does not prove destroy-on-close or a fresh reopen). Completion rests on the built-binary measurement (measured on the runner fixture) and on `"create": false` with the `TauriShell` create-on-open and destroy-on-close code path. | phase-4-closeout |
| NFR-012 | Process Attribution · Proven/Estimated/Unattributed를 분리 표시 | [§18, L2436](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-MTR-03 | Phase 1 | Complete | Complete | `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` separately observes Proven, Estimated and Unattributed native-process CPU; prior completeness evidence remains in the closing list. | phase-1-attribution-2026-11-23 |
| NFR-013 | Privacy · 대화·쿠키·토큰의 서버 전송 **0** | [§18, L2437](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-SWP-21 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1 pass (cycle `phase-3-conversation-cache`); only item 2 (EXTERNAL, a full-product privacy check including vendor traffic) remains. Item 1 `arc-cli --test sweep_conversations` `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token`. | phase-3-conversation-cache |
| NFR-014 | Fault tolerance · Daemon 장애 시 신규 non-destructive Job fail-open | [§18, L2438](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-TRF-06 | Phase 0 | Complete | Complete | [GV-N14](.arc-verify/governor/integration.json#/nativeAcceptance/cases/13); [105 CLI checks](.arc-verify/governor/integration.json#/task8/checks/cli-compatibility); bounded daemon unavailability permits the supported non-destructive command to execute once. | governor-2026-11-13 |
| NFR-015 | GC failure · 소유권 불확실하면 실패/보호 처리, 삭제하지 않음 | [§18, L2439](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`, `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` and `arc-cli --test sweep_processes` `unowned_same_name_process_is_never_signalled`: each uncertain-ownership candidate is kept and recorded as a protected skip `ownership_unverified`. | phase-3-owned-resources |
| NFR-016 | Install/Uninstall · 사용자 설정/다른 Vendor Hook 손상 **0** | [§18, L2440](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-PLG-03 | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1-2 and 4 (§7.4 items 1-5): `setup_lifecycle::nfr_016_install_uninstall_round_trip_keeps_every_non_arc_byte_and_running_jobs`, `setup_lifecycle::uninstall_consent::nfr_016_dec_023_uninstall_after_install_refuses_without_consent_and_writes_nothing` and `setup_lifecycle::hook_vendor::dec_023_setup_installs_and_removes_a_hook_only_vendor_through_plugins_install` (built `arcctl`, real daemon, temporary HOME, launchctl stub; every non-ARC file and other-vendor hook byte-identical); item 3: `binary::install_transaction::at_plg_03_sigint_and_sigterm_at_the_held_lock_leave_the_previous_bytes` and `binary::install_transaction::at_plg_03_a_real_signal_in_the_masked_window_restores_the_previous_pair`. Remaining: 5 (EXTERNAL: a real `launchctl bootout` of the account; install/uninstall on Windows and Linux). | phase-5-install-release |
| NFR-017 | Cross-platform · macOS·Windows의 핵심 UI/Daemon/GC E2E 통과 | [§18, L2441](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) item 1: `arc-daemon --test resident` `lifecycle::resident_contract_holds_until_sigterm`; item 2: `arc-desktop --test daemon_bridge` `records_exit_zero` and `daemon_survives_desktop_exit`, `arc-desktop --test lifecycle` `close_request_hides_existing_window` and `reopen_reuses_window`; item 3: `arc-cli --test sweep_headless` `journey::headless_sweeper_journey_and_candidate_count`. Remaining: 4 (EXTERNAL: the same UI, Daemon and GC E2E on Windows). | phase-5-install-release |
| NFR-018 | CLI Headless · GUI 없이 Meter/Traffic/Sweeper 주요 동작 | [§18, L2442](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#nfr-018--headless-meter-traffic-and-sweeper-l2442) Items 1-3 pass; only item 4 (EXTERNAL, headless operation on Windows/WSL) remains. Items 1-2: [105 CLI checks](.arc-verify/governor/integration.json#/task8/checks/cli-compatibility); [synchronized observations](.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence). Item 3: `arc-cli --test sweep_headless` `journey::headless_sweeper_journey_and_candidate_count` (built `arcctl`, real daemon, offline docker stub: roots add/list, switches, `sweep scan`, `sweep run --scan-only`, `sweep inventory`, `sweep run --now`; zero removals, Docker delete calls and `gc.delete.started` rows during scans), with `older_peer::an_older_sweep_v1_daemon_reports_scan_and_inventory_unsupported_without_a_destructive_fallback`. | phase-3-headless-sweeper |
| NFR-019 | Accessibility · keyboard navigation, screen-reader label, contrast 검증 | [§18, L2443](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: the existing Governor checks and `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)"; item 2: `governor.test.ts` "WCAG contrast of applied theme tokens (NFR-019 item 2)" (text 4.5:1, UI boundaries 3:1, light and the identical dark state). Remaining: 3 (EXTERNAL: human VoiceOver). | phase-4-traffic-polish |
| NFR-020 | Localization · UI 문자열 외부화, 영어 기본/한국어 지원 설계 | [§18, L2444](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) items 1-2: `contracts.test.ts` "NFR-020 localization catalogs", `dashboard.test.ts` "NFR-020 localization of the production Dashboard" (ko-KR and en-US renders, no English catalog text in ko-KR, English fallback, no language control), `bridge-client.test.ts` tray labels and `phase4_pressure_alerts::phase4_tray_labels_are_set_through_the_registered_command`. | phase-4-traffic-polish |
| NFR-021 | Crash recovery · Job/Lease/GC state reconciliation 테스트 통과 | [§18, L2445](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-TRF-10, AT-SWP-10 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-closeout`); only item 4 (EXTERNAL, real vendor jobs and real power loss) remains. Item 1 the existing `arc-daemon --test traffic_resilience` `restart::at_trf_10_forced_daemon_kill_keeps_one_active_permit_and_one_start`; item 2 `arc-cli --test sweep_owner_merge` `restart::nfr_021_item_2_restart_keeps_live_leases_and_releases_exited_and_reused_pid_holders`: SIGKILLed at the observed browser-delete barrier, the restarted daemon keeps the live holder's lease ACTIVE, releases and audits (`session.closed`) the exited holder's and the reused-PID holder's (start time differs; simulated by a fixture rewrite), and deletes the profile only after every lease is released; item 3 the existing `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets`. Item 2 is proven for browser-profile leases. | phase-3-closeout |
| NFR-022 | Startup · 로그인 후 daemon health, tray health 체크 자동 통과 | [§18, L2446](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-GUI-01 | Phase 0 | Blocked | Blocked | Both numbered cases, the installed daemon and the installed tray passing their health checks after a real login, are external: each needs an installed login service and tray. Neither was run, selected or claimed; the row holds no HOST case. See [closing](closing.md#phase-1-entry-assessment). | phase-1-entry-2026-11-22 |
| NFR-023 | Data retention · Raw metric sampling이 DB를 무한 팽창시키지 않음 | [§18, L2447](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test: `traffic_policy::mtr_014_raw_samples_roll_up_then_delete_and_rows_stay_bounded`. Raw and rollup row counts stay bounded across three seeded batches older than 72 h, each rolled up and deleted by the started daemon's own schedule. Not a long-run soak. | phase-1-meter-policy-2026-11-22 |
| NFR-024 | Packaging · 코드 서명/공증/체크섬 검증(채널별 요구) | [§18, L2448](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1, 6, 8, 9: `release_integrity::manifest_cases::release_manifest_round_trip_lists_every_artifact_and_verifies_signed`; items 2-5, 7: `release_integrity::manifest_cases::release_verify_refuses_each_case_naming_the_file_and_exiting_non_zero`, with items 5 and 8 at generation in `release_integrity::manifest_cases::release_manifest_refuses_split_versions_and_incomplete_releases_writing_nothing`; item 10: `release_integrity::disclosure_cases::nfr_024_item_10_adapter_permission_disclosure_is_carried_and_verified`; item 11: `setup_lifecycle::dec_023_consent_precedes_the_first_write_and_refusals_write_nothing` (refusal before the first write) and `setup_lifecycle::manifest_install::nfr_024_setup_install_verifies_a_complete_signed_release_then_installs` (success path). Test Ed25519 key only. Remaining: 12-17 (EXTERNAL: Developer ID signing and notarization; Windows/Linux installers and packages; marketplace metadata and the published license text; a live advisory-database audit; release-pipeline provenance; npm/Bun and Cargo publication tied to one tag). | phase-5-install-release |
| NFR-025 | Observability · 모든 destructive event에 reason/identity/audit ID | [§18, L2449](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-SWP-01, AT-SWP-04, AT-SWP-05 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows` (`gc_reason`, ownership evidence and every `gc.*` row joined to its ledger id), `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed` (VERIFIED row with its reason, masked path and the profile's `device:inode` identity read before removal, 32-character audit id) and `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded` (`orphan process` reason, the signalled executable's `device:inode` identity checked against the file system, masked ` · pid` path and 32-character audit id on every `gc.*` row); item 2 the existing `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else` and `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`. | phase-3-owned-resources |
| NFR-026 | Determinism · 동일 정책/상태면 Safety Validator 결과 재현 가능 | [§18, L2450](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | AT-SWP-09 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_safety` `nfr_026_same_state_same_decision_and_a_changed_identity_cancels`. | phase-3-conversation-cache |
| NFR-027 | Backpressure · GUI subscriber 느려도 daemon scheduler 정지하지 않음 | [§18, L2451](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: [GV-N08](.arc-verify/governor/integration.json#/nativeAcceptance/cases/7) and [GV-N13](.arc-verify/governor/integration.json#/nativeAcceptance/cases/12); item 2: `stalled_subscriber::stalled_subscriber_never_stalls_a_build_admission_and_is_closed_and_audited` (`arc-daemon --test bounded`; a built `arcctl exec` Build is granted during the stall, and the stalled connection is closed, counted and audited). | phase-4-traffic-polish |
| NFR-028 | Power/thermal · 배터리/발열 상태를 지원 OS에서 학습 입력으로 이용 가능 | [§18, L2452](ARC_SRS_2026-11-06.md#18-성능운영비기능-요구사항-nfrslo) | None — §21 declares no dedicated acceptance-test heading for this individual obligation. | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1-2: `arc-platform` `power::tests::the_native_reader_returns_a_valid_state_on_this_host` (macOS: AC or battery, thermal pressure and Low Power Mode read, none `unsupported`) and `power::tests::unsupported_is_never_zero_and_holds_follow_the_reading`; items 2-3: `power_capability::adr_012_status_json_advertises_macos_resource_controls_and_the_native_power_sample` (production daemon `arcctl meter power`); item 4: `power_capability::nfr_028_battery_and_thermal_samples_hold_growth_pause_exploration_and_record_the_reason`, with `arc-daemon` `connection::install_release_dispatch::power::tests::the_learning_holds_match_the_wire_reasons_for_every_reading`; item 5: `power_capability::nfr_028_an_ac_sample_grows_and_explores_as_before`; item 6: `power_capability::nfr_028_learning_off_freezes_the_power_input`. Only the power sample is injected. Remaining: 7 (EXTERNAL: a real battery or thermal transition; Windows and Linux power input). | phase-5-install-release |

## Acceptance-test inventory

These 47 rows refer to actual §21 Gherkin headings. GV-N and G01–G13 below are additional mission case keys, not replacements for AT IDs. In particular, **AT-GUI-03 changes a Sweeper switch**; Governor G05 does not execute it. AT-TRF-01 requires real vendor Hooks and `bun run build`; the one-slot Governor sequence does not certify that breadth. Mapped requirement IDs are reciprocal with the requirement inventory. Three UI cases map to source-only UI clauses/catalogs, with explicit reasons rather than a fabricated requirement ID.

### Traffic acceptance

| Acceptance-test ID | Scenario | Source | Requirement ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| AT-TRF-01 | 다중 벤더 전역 큐 | [AT-TRF-01, L2617](ARC_SRS_2026-11-06.md#at-trf-01-다중-벤더-전역-큐) | VND-006, DET-003, DET-004, TRF-001, TRF-002, TRF-004, TRF-015 | Phase 1 | Complete | Complete | The [closing list](closing.md#remaining-phase-1-inventories) retains the Claude/Cursor coordinator tests. Item 2: `agent_test_journey::at_trf_01_codex_claude_installed_hooks_share_one_build_slot` installs contract-derived hooks and executes offline children in both arrival orders against one real daemon; the second child waits, each starts once, high-water is one and permits release. This is not a live vendor session. | phase-1-hook-disk-writer-2026-11-24 |
| AT-TRF-02 | 원격 GitHub Actions 우회 | [AT-TRF-02, L2629](ARC_SRS_2026-11-06.md#at-trf-02-원격-github-actions-우회) | DET-005, DET-006, TRF-006, SAFE-008, NFR-007 | Phase 0 | Complete | Complete | The [installed-hook execution](closing.md#integration-evidence-and-outstanding-boundary) ties the simulated event to the real daemon and stub child while a Build permit is held; named shell tests preserve the default-state command and native result. | phase-0-closure-2026-11-21 |
| AT-TRF-03 | 로컬 Docker Build | [AT-TRF-03, L2639](ARC_SRS_2026-11-06.md#at-trf-03-로컬-docker-build) | DET-011, TRF-003 | Phase 2 | Complete | Complete | [Numbered cases](closing.md#at-trf-03--local-docker-build) pass in [local_container](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_locality/local_container.rs): with an isolated Docker context and Buildx builder on a proven local endpoint, `docker buildx build .` is recorded BUILD with compute location `LOCAL_CONTAINER` on `arcctl exec` and `hook-exec`, waits with zero stub starts while a separate Build permit is held, then runs once with one released BUILD reservation; `arcctl classify` names the location and contacts no socket. macOS-only, with an injected listener inventory and an offline docker stub; no live Docker engine ran. | phase-0-locality-desktop-2026-11-22 |
| AT-TRF-04 | 원격 Docker Builder | [AT-TRF-04, L2648](ARC_SRS_2026-11-06.md#at-trf-04-원격-docker-builder) | DET-005, DET-011, TRF-006, SAFE-008, NFR-007 | Phase 2 | Complete | Complete | The [built CLI and real-daemon Buildx test](../../crates/arc-daemon/tests/managed_exec/capture_integration/held.rs#gh_and_buildx_same_execution_bypass_held_permit_and_buildx_cli_is_metered) passed with a remote builder selected from offline config while a separate local Build permit was held. Its stub ran once without a new queue entry or reservation, and the same job recorded local CLI CPU accounting separately. | endpoint-capture-2026-11-20 |
| AT-TRF-05 | 중첩 실행 이중 Permit 방지 | [AT-TRF-05, L2657](ARC_SRS_2026-11-06.md#at-trf-05-중첩-실행-이중-permit-방지) | DET-012, TRF-008, NFR-009 | Phase 1 | Complete | Complete | [Numbered cases](closing.md#at-trf-05--nested-execution-without-a-second-permit) 1 to 6 pass in `at_trf_05_nested_hook_test_shares_the_root_test_permit` ([agent_test_journey](../../crates/arc-daemon/tests/agent_test_journey.rs)): with a real daemon and TEST window 1, `bun run test` through the installed Claude hook holds one TEST permit; its `vitest` stub runs the command the installed hook returns for `cargo test`, which is recorded on the root job by verified ancestry with no permit of its own, permit high-water 1, no QUEUED notice and one start; the permit is released after the root exits. The hook payload is derived from the recorded Claude Code 2.1.327 event and the tools are offline stubs; no live vendor session ran. See [assessment](closing.md#agent-test-journey-and-project-fairness). | phase-1-entry-2026-11-22 |
| AT-TRF-06 | Fail-open | [AT-TRF-06, L2667](ARC_SRS_2026-11-06.md#at-trf-06-fail-open) | TRF-007, SAFE-011, NFR-014 | Phase 1 | Complete | Complete | [Numbered cases](closing.md#at-trf-06--fail-open) 1 to 5 pass in `at_trf_06_installed_hook_cargo_test_fails_open_exactly_once` ([agent_test_journey](../../crates/arc-daemon/tests/agent_test_journey.rs)): with no daemon reachable, the command the installed Claude hook returns for `cargo test` runs the offline cargo stub once with unchanged arguments, working directory, environment, streams and exit status 17; stderr carries exactly one `TRACKING_UNAVAILABLE` notice; the database files and `runtime.json` stay byte-identical, no socket appears and a bystander process stays alive; three hook failures emit no decision and the literal runs unchanged. No destructive GC exists to run in this slice; item 4 is shown by absence. No live vendor session ran. See [assessment](closing.md#agent-test-journey-and-project-fairness). | phase-1-entry-2026-11-22 |
| AT-TRF-07 | 종료 코드 보존 | [AT-TRF-07, L2677](ARC_SRS_2026-11-06.md#at-trf-07-종료-코드-보존) | TRF-005, MTR-003 | Phase 1 | Complete | Complete | [105 CLI checks](.arc-verify/governor/integration.json#/task8/checks/cli-compatibility); [synchronized observations](.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence); cycle 22 [gates](../../.arc-verify/cycle-22/gates.json)/[QA](../../.arc-verify/cycle-22/qa.json) retain historical EXITED/17 and failed projections. Python [native semantics](../../crates/arc-daemon/tests/traffic_python_tests.rs#native_python_execution_semantics) and [registered semantics](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#registered_python_execution_semantics) compare success/failure and native exits 0/1/17; [registered lifecycle](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#registered_python_lifecycle_and_compatibility) preserves SIGTERM and pytest SIGINT (native exit 2). Same-ID SQLite/CLI/registered bridge/Meter outcomes and permit release reconcile in the [focused receipts](#focused-python-test-acceptance-evidence). No uncertain outcome is promoted to success or zero. [Test-performance integration](#test-performance-integration-evidence-2026-11-18) retains this evidence scope; final gates remain pending. | test-performance-2026-11-18 |
| AT-TRF-08 | 공정성 | [AT-TRF-08, L2687](ARC_SRS_2026-11-06.md#at-trf-08-공정성) | TRF-001, TRF-013, TRF-015 | Phase 1 | Complete | Complete | [Numbered cases](closing.md#at-trf-08--fairness-between-projects) 1 to 3 pass in `at_trf_08_project_b_is_granted_after_at_most_one_project_a_job` ([project_fairness](../../crates/arc-daemon/tests/project_fairness.rs)): with built `arcctl exec`, a real daemon, offline stubs and Build window 1, project A queues 100 builds and project B one while a separate permit is held, each confirmed from SQLite; after the release at most one A build is granted before B; B records `project_fair_turn`, read through SQLite and `arcctl job diagnostics`; 97 A builds are cancelled with zero starts, the rest run once in order and all permits are released, with zero daemon rejections. Interactive priority, vendor fairness, aging and backfilling are TRF-013 and are not claimed. See [assessment](closing.md#agent-test-journey-and-project-fairness). | phase-1-entry-2026-11-22 |
| AT-TRF-09 | 중복 이벤트 | [AT-TRF-09, L2697](ARC_SRS_2026-11-06.md#at-trf-09-중복-이벤트) | VND-009, TRF-004, NFR-009 | Phase 1 | Complete | Complete | Both HOST cases of the [closing list](closing.md#remaining-phase-1-inventories) have named passing tests; case 1 is `hook_event_identity::at_trf_09_redelivered_claude_event_creates_one_job_and_one_permit` and `hook_event_identity::at_trf_09_redelivered_cursor_event_creates_one_job_and_one_permit`: the recorded Claude Code 2.1.327 and Cursor preToolUse events, delivered twice to the installed hook, give one keyed command, one job and one permit (high-water 1); the redelivery runs once with unchanged streams and exit status and is recorded on the existing job. A live vendor redelivery is not claimed. | phase-1-resilience-2026-11-22 |
| AT-TRF-10 | 데몬 재시작 | [AT-TRF-10, L2706](ARC_SRS_2026-11-06.md#at-trf-10-데몬-재시작) | TRF-007, TRF-009, MTR-002, NFR-021 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing test; case 3 is `traffic_resilience::restart::at_trf_10_forced_daemon_kill_keeps_one_active_permit_and_one_start`: across `SIGKILL` of the daemon a scheduled build keeps one ACTIVE permit and one start, its PID and start time are rechecked and nothing is replayed. Vendor, Meter and GC recovery breadth of other rows is not claimed here. | phase-1-resilience-2026-11-22 |
| AT-TRF-11 | 알 수 없는 실행 | [AT-TRF-11, L2716](ARC_SRS_2026-11-06.md#at-trf-11-알-수-없는-실행) | DET-007, SAFE-011 | Phase 0 | Complete | Complete | The runner passed [custom shell execution](../../crates/arc-daemon/tests/managed_exec/remote_unknown.rs): `arcctl exec` records UNKNOWN/OBSERVE, starts the real custom program once while a Build permit is held, and preserves arguments, cwd, environment, streams and exit status without adding a queue entry or reservation. | remote-locality-2026-11-19 |
| AT-TRF-12 | 혼합 명령 | [AT-TRF-12, L2725](ARC_SRS_2026-11-06.md#at-trf-12-혼합-명령) | DET-001, DET-005, DET-016, TRF-006 | Phase 2 | Complete | Complete | [Numbered cases](closing.md#at-trf-12--mixed-command) pass in [closing_exec/stages](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_exec/stages.rs) and [closing_shell/stages](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_shell/stages.rs): for `bun test && gh workflow run ci.yml` through the installed hook and `arcctl exec -- bash -c`, the Test stage is TEST/HOST_LOCAL, waits for a held TEST permit and runs once; the gh stage is REMOTE_CI with no queue entry or reservation while a Build permit is held; both stages are linked to the one request and shell semantics are native. The daemon ran with a four-core Traffic budget and offline stubs; no live GitHub dispatch ran. | phase-0-locality-desktop-2026-11-22 |

### Meter acceptance

| Acceptance-test ID | Scenario | Source | Requirement ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| AT-MTR-01 | CPU Core-seconds | [AT-MTR-01, L2736](ARC_SRS_2026-11-06.md#at-mtr-01-cpu-core-seconds) | MTR-003 | Phase 1 | Complete | Complete | [Numbered cases](closing.md#remaining-phase-1-inventories) 1 and 2 pass in `at_mtr_01_two_workers_ten_seconds_reaped_descendants_persist_on_all_surfaces` ([job_meter_acceptance/calibration](../../apps/desktop/src-tauri/tests/job_meter_acceptance/calibration.rs)): a managed job of two native workers for about ten seconds is recorded in CPU core-seconds within tolerance of an independent C `getrusage` reference, and SQLite, the CLI and the registered desktop bridge agree before and after a daemon restart; the host CPU percentage is a separate, typed snapshot read without a job identity. The earlier assessment named no missing case, only pending final gates. The test belongs to `arc-desktop` and is run by the runner's workspace check, not by this integration; the rendered dashboard is not part of the evidence. | phase-1-entry-2026-11-22 |
| AT-MTR-02 | 디스크 쓰기와 점유량 분리 | [AT-MTR-02, L2745](ARC_SRS_2026-11-06.md#at-mtr-02-디스크-쓰기와-점유량-분리) | MTR-009, MTR-010 | Phase 1 | Complete | Complete | `meter_quality::meter_quality_footprint_sessions_and_rollups_use_production_paths` observes cumulative written bytes, end allocated footprint and delta for a queued and granted BUILD and a paused unreserved BUILD. | phase-1-attribution-2026-11-23 |
| AT-MTR-03 | 미귀속 프로세스 | [AT-MTR-03, L2755](ARC_SRS_2026-11-06.md#at-mtr-03-미귀속-프로세스) | MTR-007, MTR-015, NFR-012 | Phase 1 | Complete | Complete | `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` observes an outside native CPU burner as Unattributed and not under a vendor. | phase-1-attribution-2026-11-23 |

### Learning acceptance

| Acceptance-test ID | Scenario | Source | Requirement ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| AT-POL-01 | Gradle 병렬도 학습 | [AT-POL-01, L2765](ARC_SRS_2026-11-06.md#at-pol-01-gradle-병렬도-학습) | TRF-011, TRF-016, POL-002, POL-004, POL-005, POL-006 | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-2 pass in `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window` (Gradle-like stub builds under injected Warning with swap growth; audited `window_shrunk` evidence). Remaining: 3 (EXTERNAL: real Gradle builds of a real user project). | phase-4-self-tuning |
| AT-POL-02 | 모델 예측 실패 복구 | [AT-POL-02, L2774](ARC_SRS_2026-11-06.md#at-pol-02-모델-예측-실패-복구) | TRF-011, TRF-016, POL-001, POL-003, POL-004, POL-007 | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-2 pass in `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `safety`: `under_prediction_critical` fallback recorded, a new Test admitted with the static reservation, running jobs keep running). `policy_fair_turn::a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence` keeps adaptation ON, grows the Test window to 2, then proves a Critical underprediction on a learned fair-turn Build restores the static reservation and makes the second simultaneous Test wait at window 1 with `fallback_reason` recorded. The running Build exits normally. Remaining: 3 (EXTERNAL: an OS-raised Critical pressure event). | phase-4-self-tuning |
| AT-POL-03 | Learning OFF | [AT-POL-03, L2784](ARC_SRS_2026-11-06.md#at-pol-03-learning-off) | POL-010 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-2 pass in `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` through built `arcctl exec -- cargo` and the real daemon. | phase-4-self-tuning |

### Sweeper acceptance

| Acceptance-test ID | Scenario | Source | Requirement ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| AT-SWP-01 | 확인된 고아 CLI 종료 | [AT-SWP-01, L2795](ARC_SRS_2026-11-06.md#at-swp-01-확인된-고아-cli-종료) | SWP-001, SWP-002, SWP-003, SWP-004, SWP-005, SWP-006, SWP-013, SAFE-001, SAFE-002, SAFE-014, NFR-025 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real vendor CLI child) remains. Items 1 and 3: `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`; item 2: `at_swp_01_escalation_survivor_is_reverified_then_force_killed` and `at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm` (a recorded UID changed after SIGTERM: no SIGKILL, `identity changed`). | phase-3-owned-resources |
| AT-SWP-02 | 활성 구버전 Claude 보호 | [AT-SWP-02, L2807](ARC_SRS_2026-11-06.md#at-swp-02-활성-구버전-claude-보호) | SWP-003, SAFE-002, SAFE-014, NFR-008 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-owned-resources`); only item 2 (EXTERNAL, a real Claude Code process older than the installed version) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`. | phase-3-owned-resources |
| AT-SWP-03 | 개인 Chrome 보호 | [AT-SWP-03, L2816](ARC_SRS_2026-11-06.md#at-swp-03-개인-chrome-보호) | SWP-008, SAFE-003, NFR-008 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`); only item 3 (EXTERNAL, a real Chrome) remains. Items 1-2: `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`. | phase-3-owned-resources |
| AT-SWP-04 | 에이전트 전용 브라우저 삭제 | [AT-SWP-04, L2825](ARC_SRS_2026-11-06.md#at-swp-04-에이전트-전용-브라우저-삭제) | SWP-007, SWP-012, SWP-013, SWP-021, SWP-022, SAFE-006, NFR-025 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`); only item 4 (EXTERNAL, a real Playwright Chromium profile) remains. Items 1-3: `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed` (the orphan gets SIGTERM through the frozen termination interface while its profile exists, with no `ARC_REAPER`; profile, trace, video and HAR directories removed and VERIFIED with measured bytes). | phase-3-owned-resources |
| AT-SWP-05 | dirty disposable Worktree 삭제 | [AT-SWP-05, L2837](ARC_SRS_2026-11-06.md#at-swp-05-dirty-disposable-worktree-삭제) | SWP-009, SWP-010, SWP-012, SWP-013, SWP-020, SAFE-004, SAFE-005, SAFE-006, NFR-025 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`. | phase-3-owned-resources |
| AT-SWP-06 | 직접 만든 Worktree 보호 | [AT-SWP-06, L2850](ARC_SRS_2026-11-06.md#at-swp-06-직접-만든-worktree-보호) | SWP-004, SWP-009, SAFE-005 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`. | phase-3-owned-resources |
| AT-SWP-07 | Main Worktree 보호 | [AT-SWP-07, L2860](ARC_SRS_2026-11-06.md#at-swp-07-main-worktree-보호) | SWP-011, SAFE-004, NFR-008 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`. | phase-3-owned-resources |
| AT-SWP-08 | 오래된 대화 삭제 | [AT-SWP-08, L2868](ARC_SRS_2026-11-06.md#at-swp-08-오래된-대화-삭제) | SWP-013, SWP-014, SAFE-009, SAFE-015 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-conversation-cache`); only item 4 (EXTERNAL, a real vendor adapter record) remains. Items 1-2 `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive`; item 3 `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token`. Conversation GC addresses a record only through macOS volfs (`/.vol/<device>/<inode>`); on a volume without volfs no record is claimed and nothing is deleted. | phase-3-conversation-cache |
| AT-SWP-09 | 경로 바뀜 보호 | [AT-SWP-09, L2880](ARC_SRS_2026-11-06.md#at-swp-09-경로-바뀜-보호) | SWP-012, SAFE-006, SAFE-012, NFR-026 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed`: a candidate swapped for another directory and one replaced by a symlink after the claim are cancelled at the pre-delete revalidation (`path changed`, FAILED); nothing is removed and the symlink is not followed. | phase-3-owned-resources |
| AT-SWP-10 | GC 중 데몬 Crash | [AT-SWP-10, L2888](ARC_SRS_2026-11-06.md#at-swp-10-gc-중-데몬-crash) | SWP-018, SAFE-006, SAFE-012, NFR-010, NFR-021 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets`: killed at the observed `browser-delete` barrier in DELETING and restarted, the replaced target is recorded `path changed` with no `gc.delete.completed` and kept, and the unchanged target finishes VERIFIED. | phase-3-owned-resources |
| AT-SWP-11 | Scan Only | [AT-SWP-11, L2898](ARC_SRS_2026-11-06.md#at-swp-11-scan-only) | SWP-017, SWP-020 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `scan_only_and_switch_off_record_candidates_and_delete_nothing`, `arc-cli --test sweep_browsers` `scan_only_and_switch_off_record_estimated_candidates_and_delete_nothing` and `arc-cli --test sweep_processes` `scan_only_and_the_switch_off_record_candidates_and_signal_nothing`: candidates recorded ELIGIBLE with an estimated size, nothing deleted or signalled. | phase-3-owned-resources |
| AT-SWP-12 | 스위치 OFF | [AT-SWP-12, L2907](ARC_SRS_2026-11-06.md#at-swp-12-스위치-off) | SWP-014, SWP-017 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_conversations` `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record`: with the switch OFF the past-TTL record is listed (protected `sweeper.conversations off`), nothing is deleted and `gc.conversation.removed` stays 0. | phase-3-conversation-cache |
| AT-SWP-13 | 브라우저 공유 참조 | [AT-SWP-13, L2915](ARC_SRS_2026-11-06.md#at-swp-13-브라우저-공유-참조) | SWP-021, SWP-022, SAFE-002 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active`. | phase-3-owned-resources |
| AT-SWP-14 | 잘못된 PID 재사용 | [AT-SWP-14, L2924](ARC_SRS_2026-11-06.md#at-swp-14-잘못된-pid-재사용) | SWP-006, SAFE-001, SAFE-014 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-owned-resources`); only item 2 (EXTERNAL, a real OS PID reassignment) remains. Item 1: `arc-cli --test sweep_processes` `at_swp_14_recorded_identity_mismatch_is_never_signalled`. | phase-3-owned-resources |
| AT-SWP-15 | 등록 폴더의 오래된 빌드 산출물 삭제 | [AT-SWP-15, L2933](ARC_SRS_2026-11-06.md#at-swp-15-등록-폴더의-오래된-빌드-산출물-삭제) | SWP-013, SWP-020, SWP-026, SWP-027, SWP-028, SWP-030, SWP-031, SAFE-006 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`. | phase-3-sweep-foundation |
| AT-SWP-16 | 미등록 폴더 보호 | [AT-SWP-16, L2945](ARC_SRS_2026-11-06.md#at-swp-16-미등록-폴더-보호) | SWP-026, SWP-027, SWP-031, SAFE-005 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Item 1 passes: `sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`. | phase-3-sweep-foundation |
| AT-SWP-17 | 의존성 디렉터리 기본 보호와 monorepo | [AT-SWP-17, L2954](ARC_SRS_2026-11-06.md#at-swp-17-의존성-디렉터리-기본-보호와-monorepo) | SWP-020, SWP-026, SWP-029, SWP-030, SWP-031 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-2 pass: `sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`. | phase-3-sweep-foundation |
| AT-SWP-18 | 활성 빌드 보호 | [AT-SWP-18, L2966](ARC_SRS_2026-11-06.md#at-swp-18-활성-빌드-보호) | SWP-003, SWP-030, SAFE-002, NFR-008 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Item 1 passes: `sweep_project` `protection::at_swp_18_cwd_and_open_file_each_protect_the_candidate`. | phase-3-sweep-foundation |
| AT-SWP-19 | Docker 호환 검사와 미사용 이미지 | [AT-SWP-19, L2975](ARC_SRS_2026-11-06.md#at-swp-19-docker-호환-검사와-미사용-이미지) | SWP-013, SWP-020, SWP-032, SWP-033, SWP-035 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`; `sweep_docker_cadence` `cadence::swp_032_item_1_the_daemon_checks_at_start_and_again_after_24_hours_without_a_sweep_run`. Remaining EXTERNAL: item 4 (real Docker Engine). | phase-3-sweep-foundation |
| AT-SWP-20 | 원격 Docker context 와 이름 있는 볼륨 보호 | [AT-SWP-20, L2986](ARC_SRS_2026-11-06.md#at-swp-20-원격-docker-context-와-이름-있는-볼륨-보호) | SWP-032, SWP-034, SAFE-008 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-2 pass: `sweep_docker` `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable`, `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`. | phase-3-sweep-foundation |
| AT-SWP-21 | 사용 통계 OFF | [AT-SWP-21, L2998](ARC_SRS_2026-11-06.md#at-swp-21-사용-통계-off) | SAFE-009, NFR-013 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `arc-cli --test sweep_telemetry` `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after`, `acceptance::the_bridge_switch_request_turns_telemetry_off_and_discards_the_queue`; `sweep_telemetry_boundary` `boundary::off_while_a_send_is_staged_cancels_it_before_any_byte_is_written`; `arc-daemon` `sweep::telemetry::https::tests::off_during_a_pending_write_writes_nothing_more`; `sweep_telemetry_producers` `producers::*`; `registered_commands` `sweep_telemetry::telemetry_status_registered_command_shows_three_queued_events_and_off_discards_them`. | phase-3-sweep-foundation |

### Desktop acceptance

| Acceptance-test ID | Scenario | Source | Requirement ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| AT-GUI-01 | Menu Bar / Tray | [AT-GUI-01, L3009](ARC_SRS_2026-11-06.md#at-gui-01-menu-bar--tray) | NFR-011, NFR-022 | Phase 0 | Blocked | Blocked | [HOST case 1](closing.md#desktop-shell-rows) passes: `close_request_hides_main_and_same_daemon_serves_bridge_and_cli` in [lifecycle](../../apps/desktop/src-tauri/tests/lifecycle.rs) removes the fixture window through the registered `hide_dashboard` command (since cycle `phase-4-closeout` by destroying its WebView) and the same daemon identity then answers the registered bridge and the built CLI. Case 2, the installed macOS menu bar and Windows tray after window close, needs an installed application; no native tray click or screen was observed. | phase-4-closeout |
| AT-GUI-02 | Switch-only | [AT-GUI-02, L3018](ARC_SRS_2026-11-06.md#at-gui-02-switch-only) | None — the full Settings switch catalog is declared in §15.5 without a standalone functional requirement ID. | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-4 pass in `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)" (four tests: catalogue and no numeric input, acknowledgement, refusal rollback, first-run Sweep gate) and item 5 in `arc-desktop` `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`. | phase-4-self-tuning |
| AT-GUI-03 | 스위치 적용 실패 | [AT-GUI-03, L3027](ARC_SRS_2026-11-06.md#at-gui-03-스위치-적용-실패) | None — Sweeper write-rejection feedback is declared in §15.7 without a standalone requirement ID. | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-closeout`). Item 1 `arc-desktop --test registered_commands` `sweep_switch_refusal::at_gui_03_registered_sweep_switch_set_returns_revision_exhausted_and_changes_nothing` (the real daemon refuses through the registered `sweep_switch_set` with REJECTED/REVISION_EXHAUSTED and changes nothing) and `apps/desktop/tests/lifecycle.test.ts` "Sweeper switch panel rollback (AT-GUI-03)" › "REVISION_EXHAUSTED rolls the switch back to the daemon's value, shows the cause and never re-writes"; item 2 `arc-cli --test sweep_contract` `switch_refusal::at_gui_03_revision_exhausted_refusal_through_arcctl_leaves_value_revision_and_audit_unchanged`. | phase-3-closeout |
| AT-GUI-04 | Credits 링크 | [AT-GUI-04, L3037](ARC_SRS_2026-11-06.md#at-gui-04-credits-링크) | None — About/official opener behavior is declared in §15.9 and DEC-022, outside the Requirements inventory. | Phase 0 | Blocked | Blocked | [HOST case 1](closing.md#desktop-shell-rows) passes: the test "exact SRS identity and three destinations use only the fixed native opener" in [credits.test.ts](../../apps/desktop/tests/credits.test.ts) shows GitHub and LinkedIn as icon-only Phosphor links and the Try OMA call to action, and `registered_opener_accepts_exactly_the_three_enum_destinations` in [input_validation](../../apps/desktop/src-tauri/tests/registered_commands_support/input_validation.rs) shows the registered opener command accepting only the three fixed official destinations. Case 2, opening each destination in the real default browser, was not run; the opener is a recording fake. | phase-0-locality-desktop-2026-11-22 |

### Vendor/install acceptance

| Acceptance-test ID | Scenario | Source | Requirement ID | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| AT-PLG-01 | 11종 플러그인 | [AT-PLG-01, L3048](ARC_SRS_2026-11-06.md#at-plg-01-11종-플러그인) | VND-001, VND-002, VND-003, VND-004, VND-006, VND-009, VND-012, VND-013 | Phase 2 | Complete | Complete | [Items 1-3](closing.md#other-phase-2-rows) pass: `arc-cli --test plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused` installs all 11 adapters by built `arcctl hooks install <id> --scope user` in one new HOME, each answers a documented `cargo build` event (rewrite or Guard denial), each managed command runs once through the one daemon (one socket, job records 1 → 11) and a second daemon start is refused. The per-vendor capability tests are `agent_hooks_claude`, `agent_hooks_cursor`, the Codex journey and the eight lanes' runtime and round-trip tests ([closing list](closing.md#phase-2-vendor-adapters-integration)). No live vendor session is claimed. Cycle `phase-2-vendor-adapters`. | phase-2-vendor-adapters |
| AT-PLG-02 | Codex 공개 디렉터리 제한 | [AT-PLG-02, L3058](ARC_SRS_2026-11-06.md#at-plg-02-codex-공개-디렉터리-제한) | VND-003, VND-011 | Phase 2 | Blocked | Blocked | [Items 1-2](closing.md#other-phase-2-rows) pass in `arc-cli --test codex_package` `at_plg_02_codex_package_holds_only_documented_keys_and_no_local_hooks`, `at_plg_02_validator_rejects_an_injected_hooks_key_or_hooks_file`, `at_plg_02_codex_package_generation_is_byte_identical`, `at_plg_02_package_refuses_a_foreign_out_directory_and_other_vendors` and `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one`: built `arcctl plugins package codex --out` writes only documented Agent Plugins keys with no hook, `hooks/` or `hooks.json`, deterministically, and only `arcctl hooks install codex` adds the local hook. Blocked: item 3, real directory submission validation, is EXTERNAL. Cycle `phase-2-fallback-trust`. | governor-2026-11-13 |
| AT-PLG-03 | 설치 취소와 원복 | [AT-PLG-03, L3067](ARC_SRS_2026-11-06.md#at-plg-03-설치-취소와-원복) | VND-002, VND-005, VND-008, VND-010, VND-015, NFR-016 | Phase 2 | Complete | Complete | [Items 1-2](closing.md#other-phase-2-rows) pass in `arc-cli --test binary` `install_transaction::at_plg_03_sigint_and_sigterm_at_the_held_lock_leave_the_previous_bytes` (built arcctl at the held vendor lock) and `install_transaction::at_plg_03_a_real_signal_in_the_masked_window_restores_the_previous_pair` (in-window signal through the existing checkpoint hooks), for Claude Code, Codex and Cursor; the other two vendors stay byte-identical. Cycle `phase-2-vendor-lifecycle`. | agent-hooks-2026-11-17 |
| AT-PLG-04 | 지원 불가능한 기능 표시 | [AT-PLG-04, L3076](ARC_SRS_2026-11-06.md#at-plg-04-지원-불가능한-기능-표시) | VND-004, VND-013 | Phase 2 | Complete | Complete | [Items 1-6](closing.md#at-plg-04--unsupported-features-are-downgraded) pass on the CLI in [plugins_cli](../../crates/arc-cli/tests/plugins_cli.rs) `at_plg_04_every_downgraded_vendor_is_observe_on_the_cli_and_never_rewrite_or_managed`. With Kiro and Command Code installed, all eight adapterless vendors show Observe, and Claude Code 3.0.0, Cursor 2025.1.1 and Codex 0.5.0 show Observe as outside the tested range. The desktop Plugins view shows the same in the Bun case 'AT-PLG-04: every downgraded vendor shows Observe with its Rust reason and never Rewrite or Managed', and the registered `plugins_list` returns that record in [daemon_bridge plugins](../../apps/desktop/src-tauri/tests/daemon_bridge_support/plugins.rs). Coverage comes from the arc-daemon `downgrade::tests` unit tests. No downgraded case shows Rewrite or Managed. Item 7 is EXTERNAL. | phase-2-vendor-catalogue-2026-11-26 |

## Other declared catalogs

The SRS also formally declares decisions, goals, ADRs, metric definitions and risks. These **104 entries** have separate primary rows and counts. Closing a technical-stack decision does not close its related product goal; a risk with a tested mitigation can remain Partial. Related IDs are descriptive mappings and are never inserted into the Requirements or Acceptance cross-reference inventories.

### Product decisions

| Catalog ID | Catalog | SRS declaration | Source | Related IDs | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| DEC-001 | Product decisions | 제품명 Agent Resource Control · 표시 이름 `Agent Resource Control`, 약칭 `ARC | [§0, L85](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | §15.5; G-09 | Phase 0 | Complete | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions); [115 maintained desktop checks](.arc-verify/governor/integration.json#/task8/checks/desktop-existing); Agent Resource Control product/switch label and ARC application identity are exercised. | governor-2026-11-13 |
| DEC-002 | Product decisions | Vendor-neutral · 단일 공통 Core, 11종 초기 Vendor Adapter | [§0, L86](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-03; VND-001 | Phase 2 | Complete | Complete | [Items 1-2](closing.md#other-phase-2-rows) pass: item 1 in `plugins_descriptors::served_descriptors_and_resolutions_are_the_rust_catalogue`; item 2 in the arc-daemon unit tests `descriptors::tests::the_eight_phase_2_adapters_declare_their_proven_paths_and_no_range` and `each_vendor_has_one_valid_descriptor_within_the_status_cap`, and `plugins_single_daemon::at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`: 11 adapters behind one registry. Cycle `phase-2-vendor-adapters`. | phase-2-vendor-adapters |
| DEC-003 | Product decisions | 반드시 공용 로컬 데몬 · 사용자별 단일 Rust 데몬, GUI/CLI와 독립 | [§0, L87](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | ADR-002; VND-006 | Phase 0 | Blocked | Blocked | [HOST case 1](closing.md#desktop-shell-rows) passes: `close_request_hides_main_and_same_daemon_serves_bridge_and_cli` in [lifecycle](../../apps/desktop/src-tauri/tests/lifecycle.rs) builds the application through `configure_with_ports`; one private real daemon answers the registered `daemon_health` command and the built `arcctl status`, and a job started with `arcctl exec` is read back through the registered `job_by_id`. Case 2, per-user installation and lifecycle on the required platforms, needs an installed product on each platform and was not run. | phase-0-locality-desktop-2026-11-22 |
| DEC-004 | Product decisions | macOS 메뉴바 / Windows 트레이 · 창 닫기는 Hide, Daemon은 계속 동작 | [§0, L88](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | AT-GUI-01; NFR-011 | Phase 0 | Blocked | Blocked | [HOST case 1](closing.md#desktop-shell-rows) passes: in `close_request_hides_main_and_same_daemon_serves_bridge_and_cli` in [lifecycle](../../apps/desktop/src-tauri/tests/lifecycle.rs) the registered `hide_dashboard` command removes the `main` window (since cycle `phase-4-closeout`, R-015 item 2 destroys its WebView instead of hiding it), the last window's exit request is prevented once, nothing quits and the bridge stays open, while the daemon keeps its process identity. The Destroyed event is delivered by the test because Tauri's mock runtime does not emit it; no native close event is delivered. Case 2, installed macOS menu-bar and Windows tray behavior, needs an installed application and was not run. | phase-4-closeout |
| DEC-005 | Product decisions | Rust/Tokio/SQLite · 자원 관리를 위해 별도 LLM이나 장기 상주 Node 프로세스 불필요 | [§0, L89](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | ADR-002, ADR-003 | Phase 0 | Complete | Complete | [writer/launch checks](.arc-verify/governor/integration.json#/task8/checks/daemon-governor-verified); [storage/transaction checks](.arc-verify/governor/integration.json#/task8/checks/storage-integration); production Rust/Tokio/SQLite daemon and bounded writer execute on the maintained stack. | governor-2026-11-13 |
| DEC-006 | Product decisions | Frontend TS 7 / React 19 · 이전 TS 6·Svelte 제안 폐기 | [§0, L90](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | ADR-011 | Phase 0 | Complete | Complete | [TypeScript 7 no-emit check](.arc-verify/governor/integration.json#/task8/checks/desktop-typecheck); [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions); [pinned React 19/TS7](apps/desktop/package.json). | governor-2026-11-13 |
| DEC-007 | Product decisions | Bun · JS/TS 프로젝트의 패키지 매니저 확정 | [§0, L91](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | ADR-011 | Phase 0 | Complete | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions); [115 maintained desktop checks](.arc-verify/governor/integration.json#/task8/checks/desktop-existing); Bun executes the desktop suites against the maintained Bun workspace. | governor-2026-11-13 |
| DEC-008 | Product decisions | Tailwind 4 + basecn + Phosphor · Base UI 계열 컴포넌트, Lucide 혼용 지양 | [§0, L92](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | ADR-011 | Phase 0 | Complete | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions); [115 maintained desktop checks](.arc-verify/governor/integration.json#/task8/checks/desktop-existing); [pinned Base UI/Tailwind/Phosphor](apps/desktop/package.json); existing basecn components are retained. | governor-2026-11-13 |
| DEC-009 | Product decisions | Biome · JS/TS 린트·포맷 단일화 | [§0, L93](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | ADR-011 | Phase 0 | Complete | Complete | [Biome desktop check](.arc-verify/governor/integration.json#/task8/checks/desktop-lint); maintained single JS/TS lint/format route passes. | governor-2026-11-13 |
| DEC-010 | Product decisions | Meter 핵심 기능 · 현재·누적 사용량, 벤더별 비용, 절약 추정치 구분 | [§0, L94](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-01; MTR-001, MTR-003 | Phase 1 | Complete | Complete | [Numbered cases](closing.md#cycle-38-recovery-current-check): the post-ruling runner passed `dec_010_item_2_vendor_cost` and `dec_010_item_3_estimate`, the registered bridge and relevant dashboard cases. A later runner passed its gates on its tested input; this delivery needs validation. | phase-1-fairness-savings-2026-11-25 |
| DEC-011 | Product decisions | Build/Test/Lint 전체 탐지 · 언어가 아니라 **실행 도구와 실제 작업 종류** 중심으로 분류 | [§0, L95](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | DET-001, DET-003, DET-004 | Phase 2 | Complete | Complete | [Items 1-2 HOST](closing.md#dec-011--classification-by-executed-tool-and-job-kind): every DET-003 and DET-010 case is classified by the executed tool and job kind, one reason per tool family and class, with traced targets classified by their recipe leaves (`detector_catalogue_graphs::make_just_and_task_targets_trace_recipe_leaves_on_both_routes`, items 3 and 9 share the name `check` and differ). Package scripts follow `script_resolution::leaf_commands_not_script_names_determine_all_four_classes_and_same_class_chains`. Also covered by the DET-003 lane tests and `detector_corpus::fixture_scope_misclassification_rate_is_zero` (0 / 111). | phase-2-detector-catalogue-2026-11-26 |
| DEC-012 | Product decisions | 원격 CI 요청 제외 · 명령이 아닌 **실제 계산 수행 장소**를 기준으로 판정 | [§0, L96](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-02; SAFE-008 | Phase 0 | Blocked | Blocked | [HOST case 1](closing.md#locality-rows) is set from the existing named [DET-005](closing.md#det-005--remote-ci-and-ssh-exclusion) endpoint-control tests in [closing_locality](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_locality.rs), `closing_shell` and `closing_exec`, each named in closing.md; the local Docker and `act` controls are now recorded BUILD/`LOCAL_CONTAINER` and are macOS-only. Case 2, proven remote pod placement and actual Windows WSL placement, needs those external environments and was not run. Other endpoint families are not closed by this row. | phase-0-locality-desktop-2026-11-22 |
| DEC-013 | Product decisions | 전역 실행 윈도우 · Semaphore + 자원 예약 + 공정성 + 실행 시작률 제어 | [§0, L97](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-04; TRF-001, TRF-003, TRF-013, TRF-014 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 4 is `traffic_policy::dec_013_start_rate_bucket_queues_then_grants_without_lost_or_duplicated_permit`: a Build bucket of one token per 5 s set through the startup Traffic configuration holds the next build QUEUED with a free window (v1 `wait`/`fifo`, raw `start_rate` in the decision history) and its own poll is then granted once after the token time, one permit and one start, from daemon state with no elapsed-time assertion. | phase-1-meter-policy-2026-11-22 |
| DEC-014 | Product decisions | Self-Tuning · LLM 없이 온라인 계측/통계/제약된 정책 학습 | [§0, L98](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-07; POL-002, POL-005 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) item 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope`; item 2: `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window` and `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`; item 3: `learning_isolation::learning_dependency_closure_has_no_network_tls_or_ml_runtime` and `learning_isolation::learning_modules_use_no_network_process_or_model_calls`. | phase-4-self-tuning |
| DEC-015 | Product decisions | Aggressive Sweeper · 소유권 증명된 비활성 개발 자원은 삭제; 불필요한 아카이브 없음 | [§0, L99](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-05; SWP-001, SWP-005 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 the existing `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows` and `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (HOME loses exactly the record; no archive copy); item 2 the existing `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified` (AT-SWP-06). | phase-3-conversation-cache |
| DEC-016 | Product decisions | 버려진 Agent Worktree · **확실한 폐기 가능 자원**이면 dirty/untracked 포함 제거 | [§0, L100](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | SWP-009, SWP-010 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 2 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`. | phase-3-owned-resources |
| DEC-017 | Product decisions | Agent-Owned Browser · 쿠키·LocalStorage·IndexedDB·캐시·trace를 **전용 프로필과 함께 삭제** | [§0, L101](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | SWP-007, SWP-008 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed`; item 2 `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`. | phase-3-owned-resources |
| DEC-018 | Product decisions | Local conversation history · 비활성·기한 만료 이력은 **삭제**. 검색/이식/아카이브 제품 아님 | [§0, L102](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | SWP-014; AT-SWP-08 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive`; item 2 `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record` (an active session keeps its record, `owner session active`) and `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (an unexpired record is kept, `too recent`). | phase-3-conversation-cache |
| DEC-019 | Product decisions | Safety boundary · 활성 세션·개인 브라우저·소유권 불명 리소스는 삭제하지 않음 | [§0, L103](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-06; SAFE-001, SAFE-002, SAFE-003 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_processes` `at_swp_02_older_version_process_on_an_open_session_is_not_terminated`; item 2 `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`; item 3 `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`, `arc-cli --test sweep_processes` `unowned_same_name_process_is_never_signalled` and `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`. | phase-3-owned-resources |
| DEC-020 | Product decisions | Switch-only 설정 · 사용자가 TTL/코어 수/GB 임계값/YAML 편집을 할 필요 없음 | [§0, L104](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-09; AT-GUI-02 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-2 pass in `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)" and `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands` (switches only; thresholds internal, ADR-004 item 2). | phase-4-self-tuning |
| DEC-021 | Product decisions | 마켓 검색/설치 · 벤더가 허용하는 공식 마켓·카탈로그 우선, 불가하면 native install 제공 | [§0, L105](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | G-10; VND-003, VND-011 | Phase 2 | Blocked | Blocked | [Item 2](closing.md#other-phase-2-rows) passes: a native install path for each vendor, `arcctl hooks install <id>`, in `hooks_install::real_cli_dispatches_both_installers_for_user_and_workspace`, `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes`, the eight lane round-trip tests and `plugins_single_daemon::at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`. Blocked: item 1, offering an official marketplace route first, is EXTERNAL. Cycle `phase-2-vendor-adapters`. | phase-2-vendor-adapters |
| DEC-022 | Product decisions | Credit/About · GitHub/LinkedIn 아이콘 전용, `Try OMA` 표시 | [§0, L106](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | AT-GUI-04; §15.9 | Phase 0 | Blocked | Blocked | [HOST case 1](closing.md#desktop-shell-rows) passes: the test "exact SRS identity and three destinations use only the fixed native opener" in [credits.test.ts](../../apps/desktop/tests/credits.test.ts) shows the icon-only GitHub and LinkedIn Phosphor links and Try OMA. Case 2, actual browser opening of the official destinations, was not run. | phase-0-locality-desktop-2026-11-22 |
| DEC-023 | Product decisions | 사전 승인과 최소 권한 · OS 상주/종료/삭제에 필요한 승인 절차를 설치 시 명시 | [§0, L107](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | VND-008; NFR-016 | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1-2: `setup_lifecycle::dec_023_consent_precedes_the_first_write_and_refusals_write_nothing`; items 4, 5, 7, 10, 11: `setup_lifecycle::nfr_016_install_uninstall_round_trip_keeps_every_non_arc_byte_and_running_jobs`; item 8: `binary::plugin_switch::vnd_014_cursor_off_passes_through_unchanged_and_claude_code_and_codex_are_managed`, `arc-daemon --test plugins_detection` and `setup_lifecycle::hook_vendor::dec_023_setup_installs_and_removes_a_hook_only_vendor_through_plugins_install`; item 9: `arc-cli --test agent_hooks_cursor` case `approval-decisions`; item 12: §7.4 items 1-5, including `setup_lifecycle::uninstall_consent::nfr_016_dec_023_uninstall_after_install_refuses_without_consent_and_writes_nothing`. Remaining: 3, 6 and item 12's §7.4 item 6 (EXTERNAL: the OS installer signature check; the account's real launchd, login and bootout). | phase-5-install-release |
| DEC-024 | Product decisions | 개발자 책임 · 훅 차이·OS 차이·벤더 저장구조는 **어댑터로 흡수**; 사용자에게 수동 연구 요구 금지 | [§0, L108](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | VND-004, VND-013; DET-002 | Phase 2 | Blocked | Blocked | [Item 1](closing.md#other-phase-2-rows) passes: one `arcctl hooks install <id>` per vendor and scope writes its documented file and its hook answers in the vendor's documented shape, in `plugins_single_daemon::at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`, the eight lane round-trip tests and `hooks_install::vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes`. Blocked: item 2, Linux and Windows differences, is EXTERNAL. Cycle `phase-2-vendor-adapters`. | phase-2-vendor-adapters |
| DEC-025 | Product decisions | User-Scoped Project Sweep · 사용자가 등록한 폴더 아래 Git 저장소의 **gitignore된 알려진 빌드 산출물(30일)·의존성 디렉터리(90일)**를 주기 스윕. 등록 행위가 소유권 증거 | [§0, L109](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | SWP-026, SWP-027, SWP-028, SWP-029, SWP-030, SWP-031 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`, `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`; `sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`. | phase-3-sweep-foundation |
| DEC-026 | Product decisions | Local Docker Sweep · 로컬 Docker 엔진이 호환되면 미사용 이미지·정지 컨테이너·익명 볼륨을 주기 스윕. 원격 context·이름 있는 볼륨 제외 | [§0, L110](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | SWP-032, SWP-033, SWP-034, SWP-035 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-2 pass: `sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`, `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable`, `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`. Remaining EXTERNAL: item 3 (real Docker Engine). | phase-3-sweep-foundation |
| DEC-027 | Product decisions | Anonymous Usage Statistics · 익명·집계 사용 통계를 외부로 전송. 기본 **ON**, 첫 실행 동의 화면에서 OFF 가능, 경로·argv·채팅 등 식별 정보 전송 금지 | [§0, L111](ARC_SRS_2026-11-06.md#0-최종적으로-확정한-제품-결정) | SAFE-009; NFR-013; AT-SWP-21 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `seam_c`; `lifecycle.test.ts` first-run panel and startup cases; `sweep_telemetry` `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after`. Remaining EXTERNAL: item 4 (live Aptabase delivery). | phase-3-sweep-foundation |

### Product goals

| Catalog ID | Catalog | SRS declaration | Source | Related IDs | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G-01 | Product goals | CPU/RAM/Disk 소비 귀속 · 벤더·세션·프로젝트·작업별 사용량 집계, 불확실한 값은 별도 표시 | [§1.2, L137](ARC_SRS_2026-11-06.md#12-제품-목표) | MTR-001, MTR-002, MTR-003, MTR-004, MTR-005, MTR-006, MTR-007, MTR-008, MTR-009, MTR-010, MTR-011, MTR-012, MTR-013, MTR-014, MTR-015, MTR-016, MTR-017, MTR-018; AT-MTR-01, AT-MTR-02, AT-MTR-03 | Phase 1 | Complete | Complete | `meter_quality::meter_quality_footprint_sessions_and_rollups_use_production_paths` verifies session grouping; `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs` verifies vendor and project grouping; item 4 uses the existing `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`. | phase-1-attribution-2026-11-23 |
| G-02 | Product goals | 로컬 실행만 교통 정리 · 100%의 공식 원격 CI 트리거 테스트가 로컬 슬롯 미점유 | [§1.2, L138](ARC_SRS_2026-11-06.md#12-제품-목표) | DET-005, DET-006, DET-007, TRF-006; AT-TRF-02, AT-TRF-03, AT-TRF-04, AT-TRF-12 | Phase 0 | Blocked | Blocked | [HOST cases 1, 3 and 4](closing.md#locality-rows) pass: the five named remote tests take no local queue entry or reservation; `local_container_buildx_via_exec` and `local_container_buildx_via_hook_exec` (AT-TRF-03) take a BUILD reservation as a Local Container; `mixed_bun_stages_via_hook` and `mixed_bun_stages_via_exec` (AT-TRF-12) admit only the local Test stage. This is the finite set the SRS names (AT-TRF-02, 03, 04 and 12), with offline stubs and no live GitHub dispatch; it is not a measurement of every official trigger. Case 2, the remaining placement-dependent scenarios, was not run. | phase-0-locality-desktop-2026-11-22 |
| G-03 | Product goals | 여러 에이전트 공존 · 모든 지원 플러그인이 **사용자별 동일 데몬** 이용 | [§1.2, L139](ARC_SRS_2026-11-06.md#12-제품-목표) | VND-001, VND-002, VND-003, VND-004, VND-005, VND-006, VND-007, VND-008, VND-009, VND-010, VND-011, VND-012, VND-013, VND-014, VND-015, VND-016, VND-017; AT-PLG-01, AT-PLG-02, AT-PLG-03, AT-PLG-04 | Phase 2 | Complete | Complete | [Item 1](closing.md#other-phase-2-rows) passes in `arc-cli --test plugins_single_daemon` `at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`: the hooks of all 11 vendors installed in one HOME reach one per-user daemon, and a second daemon start is refused. Cycle `phase-2-vendor-adapters`. | phase-2-vendor-adapters |
| G-04 | Product goals | 개발자의 기기 반응성 유지 · ARC ON/OFF A/B 성능 시험에 작업 완료율·응답 지연 함께 측정 | [§1.2, L140](ARC_SRS_2026-11-06.md#12-제품-목표) | TRF-001, TRF-002, TRF-003, TRF-004, TRF-005, TRF-006, TRF-007, TRF-008, TRF-009, TRF-010, TRF-011, TRF-012, TRF-013, TRF-014, TRF-015, TRF-016, TRF-017, TRF-018, TRF-019, TRF-020, TRF-021, TRF-022; POL-001, POL-002, POL-003, POL-004, POL-005, POL-006, POL-007, POL-008, POL-009, POL-010, POL-011, POL-012, POL-013, POL-014; matched ON/OFF experiment (§1.2) | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: `bench_responsiveness::bench_on_off_reports_exact_completions_and_records_latency_samples_in_ms`, `bench_responsiveness::bench_reports_a_failing_workload_with_the_same_exit_codes_in_both_arms` and `bench_responsiveness::an_older_daemon_without_the_capability_gets_a_clear_unsupported_result` (built `arcctl bench responsiveness`, OFF direct and ON through built `arcctl exec` and a real daemon; completion counts, exit codes and latency in ms per arm, measured on the task fixture; no improvement asserted). Remaining: 2 (EXTERNAL: the same A/B on a real user workload). | phase-4-closeout |
| G-05 | Product goals | 자동 고아 회수 · ARC 소유권 근거가 충족된 테스트 고아를 일관되게 종료/삭제 | [§1.2, L141](ARC_SRS_2026-11-06.md#12-제품-목표) | SWP-001, SWP-002, SWP-003, SWP-004, SWP-005, SWP-006, SWP-007, SWP-008, SWP-009, SWP-010, SWP-011, SWP-012, SWP-013, SWP-014, SWP-015, SWP-016, SWP-017, SWP-018, SWP-019, SWP-020, SWP-021, SWP-022, SWP-023, SWP-024, SWP-025, SWP-026, SWP-027, SWP-028, SWP-029, SWP-030, SWP-031, SWP-032, SWP-033, SWP-034, SWP-035; AT-SWP-01, AT-SWP-04, AT-SWP-05, AT-SWP-08, AT-SWP-15, AT-SWP-17, AT-SWP-19 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, orphans from real vendor sessions) remains. Item 1 `arc-cli --test sweep_processes` `at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded`, `arc-cli --test sweep_browsers` `at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed`, `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`, `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` and `arc-cli --test sweep_caches` `swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept`; item 2 the existing `arc-cli --test sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`, `arc-cli --test sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate` and `arc-cli --test sweep_docker` `targets::at_swp_19_images_containers_exclusions_and_build_cache`. | phase-3-conversation-cache |
| G-06 | Product goals | 잘못된 삭제 차단 · 활성 세션/개인 브라우저/주 Worktree 사고 0건 | [§1.2, L142](ARC_SRS_2026-11-06.md#12-제품-목표) | SAFE-001, SAFE-002, SAFE-003, SAFE-004, SAFE-005, SAFE-006, SAFE-007, SAFE-008, SAFE-009, SAFE-010, SAFE-011, SAFE-012, SAFE-013, SAFE-014, SAFE-015; SWP-030, SWP-031, SWP-034; AT-SWP-02, AT-SWP-03, AT-SWP-06, AT-SWP-07, AT-SWP-09, AT-SWP-13, AT-SWP-14, AT-SWP-16, AT-SWP-18, AT-SWP-20, AT-SWP-21 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-closeout`); only item 2 (EXTERNAL, zero incidents on real user data over real use) remains. Item 1 `arc-cli --test sweep_safety_suite` `nfr_008_g_06_safety_acceptances_together_delete_only_their_decoys`: AT-SWP-02, 03, 06, 07, 09 (at its barrier), 13, 14, 16, 18, 20 and 21 run as one suite on one daemon; every protected object survives, every decoy is deleted, nothing is sent to a non-loopback address, and the wrong-deletion count is 0. AT-SWP-03 and 13 build on macOS only. | phase-3-closeout |
| G-07 | Product goals | 자동 정책 최적화 · 누적 관측에 기반한 동시성 변화와 이유 추적 가능 | [§1.2, L143](ARC_SRS_2026-11-06.md#12-제품-목표) | POL-001, POL-002, POL-003, POL-004, POL-005, POL-006, POL-007, POL-008, POL-009, POL-010, POL-011, POL-012, POL-013, POL-014; AT-POL-01, AT-POL-02, AT-POL-03 | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) items 1-2 pass in `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window` and `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0` (window changes from recorded outcomes with audited reasons) and `dashboard.test.ts` "policy decision explanation (MTR-013)". Remaining: 3 (EXTERNAL: the effect on a real user workload). | phase-4-self-tuning |
| G-08 | Product goals | 작은 자체 비용 · 유휴 데몬 메모리·CPU 및 Hook 지연 예산 준수 | [§1.2, L144](ARC_SRS_2026-11-06.md#12-제품-목표) | NFR-001, NFR-002, NFR-003, NFR-004, NFR-005, NFR-006, NFR-028; performance benchmarks | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1, 3, 5: `arc-daemon --test phase0_targets` `nfr_001_idle_daemon_cpu_below_half_percent_of_one_core`, `nfr_003_installed_hook_bypass_p95_overhead_within_50_ms` and `nfr_005_cached_ordinary_classification_p95_within_50_ms`; items 2 and 4: `arc-daemon --test bounded` `native_probe_then_full_100000_attempt_workload`; item 6: `arc-desktop --test registered_commands` `phase4_sample_delay::nfr_006_registered_meter_snapshot_records_a_finite_sample_to_bridge_delay`; item 7: NFR-028 items 1-6, including the Low Power Mode assertions in `power::tests::the_native_reader_returns_a_valid_state_on_this_host` and `power_capability::adr_012_status_json_advertises_macos_resource_controls_and_the_native_power_sample`. Remaining: 8 (EXTERNAL: the budgets on Windows and Linux; user-perceived UI latency; a real battery transition). | phase-5-install-release |
| G-09 | Product goals | 쉬운 UX · 일반 사용자는 스위치 외 정책 값 입력 불필요 | [§1.2, L145](ARC_SRS_2026-11-06.md#12-제품-목표) | §15.5 switches; AT-GUI-01, AT-GUI-02, AT-GUI-03, AT-GUI-04 | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-4-self-tuning-and-polish) item 1: AT-GUI-02 (`dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)", `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`); item 2: the existing AT-GUI-01, AT-GUI-03 and AT-GUI-04 named tests. Remaining: 3 (EXTERNAL: AT-GUI-01 on Windows, another platform). | phase-4-self-tuning |
| G-10 | Product goals | 마켓 가시성 · 가능한 마켓의 검색/설치 문서, 불가한 마켓의 대체 경로 제공 | [§1.2, L146](ARC_SRS_2026-11-06.md#12-제품-목표) | VND-003, VND-011, VND-012, VND-013, VND-014, VND-015, VND-016, VND-017; AT-PLG-01, AT-PLG-02, AT-PLG-03, AT-PLG-04 | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1-2: `release_integrity::routes::plugins_list_serves_install_routes_for_all_eleven_vendors` and `arc-daemon` `connection::plugins_dispatch::assembly::descriptors::install_routes::tests::every_vendor_has_a_local_fallback_and_cited_official_routes_only` (11 vendors, local fallback, cited official routes, all `not_submitted`); item 3: `dashboard.test.ts` "G-10 install routes in the Plugins view"; item 4: `docs/install.md`; item 5: `release_integrity::routes::local_fallback_installs_and_uninstalls_offline_with_a_byte_exact_undo` (runs the advertised `arcctl plugins install <vendor>` for all 11 vendors offline, byte-exact undo) and `release_integrity::routes::hook_only_local_route_refuses_a_package_and_honours_dry_run_and_workspace_scope`; item 6: the L3374 rows are unchanged. Remaining: 7 (EXTERNAL: marketplace submission and publication; the EXTERNAL items of VND-003, VND-011, VND-013 and VND-016). | phase-5-install-release |

### Architecture decisions

| Catalog ID | Catalog | SRS declaration | Source | Related IDs | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ADR-001 | Architecture decisions | OS·벤더 중립 Core + 벤더별 Native Adapter | [§4.4, L313](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | VND-004, VND-006; G-03 | Phase 2 | Complete | Complete | [Item 1](closing.md#other-phase-2-rows) passes: one vendor adapter registry (`crates/arc-cli/src/agent_hooks/registry.rs`) with one native adapter per vendor for all 11, declared by the arc-daemon unit test `descriptors::tests::the_eight_phase_2_adapters_declare_their_proven_paths_and_no_range` and exercised by `plugins_single_daemon::at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused`. Cycle `phase-2-vendor-adapters`. | phase-2-vendor-adapters |
| ADR-002 | Architecture decisions | Rust 사용자별 데몬 + 별도 React/Tauri GUI | [§4.4, L314](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | DEC-003, DEC-005 | Phase 0 | Blocked | Blocked | [HOST case 1](closing.md#desktop-shell-rows) passes: in `close_request_hides_main_and_same_daemon_serves_bridge_and_cli` in [lifecycle](../../apps/desktop/src-tauri/tests/lifecycle.rs) the separate `arc-daemon` process is reached by the desktop only through registered bridge commands and keeps serving the CLI after the GUI window is hidden. Case 2, the installed cross-platform lifecycle, was not run. | phase-0-locality-desktop-2026-11-22 |
| ADR-003 | Architecture decisions | SQLite WAL과 append-only event audit + 주기 집계 | [§4.4, L315](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | MTR-014; NFR-010, NFR-023 | Phase 1 | Complete | Complete | ADR-003: Complete. The [closing list](closing.md#remaining-phase-1-inventories) names the WAL recovery and periodic aggregation tests. Item 2 is the finite SRS §19.1 list of 19 classes. Each class has a named production-path test that the runner passed, listed in the [event-audit integration](closing.md#phase-1-event-audit-integration). Daemon, adapter and session events come through the installed Claude hook and a real daemon; job and security events through the built CLI; policy, controlled-pressure and Reaper process-outcome events through the daemon. `prior_audit_rows_remain_unchanged_after_activity_and_daemon_restart` and the per-lane restart comparisons keep prior rows unchanged. Controlled pressure does not close POL-003 or MET-007, and no file deletion or reclaimed bytes are claimed. | phase-1-event-audit-2026-11-26 |
| ADR-004 | Architecture decisions | 정책 UI Switch-only, 임계값은 Self-Tuning 내부 결정 | [§4.4, L316](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | DEC-020; POL-005; AT-GUI-02 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) item 1: AT-GUI-02 (`dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)", `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`); item 2: no numeric input in `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)", tuning only through `ARC_POLICY_TUNING_FILE`; item 3: POL-005 item 5, the ceiling and Lint floor assertions of `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`. | phase-4-self-tuning |
| ADR-005 | Architecture decisions | 명령 이름보다 **실제 실행 위치**가 Traffic 대상 결정 | [§4.4, L317](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | DET-005, DET-006, DET-011, DET-016; SAFE-008 | Phase 0 | Blocked | Blocked | [HOST cases 1 and 3 to 5](closing.md#locality-rows) pass: the named DET-005 local, remote and UNKNOWN endpoint tests; `local_container_docker_build_via_exec`, `local_container_docker_build_via_hook_exec`, `local_container_buildx_via_exec` and `local_container_buildx_via_hook_exec` in [local_container](../../crates/arc-daemon/tests/managed_exec/capture_integration/closing_locality/local_container.rs) (macOS-only, injected listener inventory); and the four `mixed_*_stages_via_*` tests for the two named compounds. Case 2, live pod and WSL placement, was not run. | phase-0-locality-desktop-2026-11-22 |
| ADR-006 | Architecture decisions | Hook 변경 불가면 Managed Launcher/Guard/Observe fallback | [§4.4, L318](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | VND-004; AT-PLG-04 | Phase 2 | Complete | Complete | [Items 1-3](closing.md#other-phase-2-rows) pass: Observe in `plugins_cli` `at_plg_04_every_downgraded_vendor_is_observe_on_the_cli_and_never_rewrite_or_managed`; the Cursor `beforeShellExecution` Guard (`hooks install cursor --grade guard`) in `arc-cli --test guard_grade` `adr_006_guard_denies_a_governed_build_with_zero_starts_and_names_the_managed_command`, `adr_006_guard_redirect_waits_on_a_held_build_permit_then_runs_once_unchanged` and `adr_006_guard_allows_every_d2_case_unchanged_and_starts_nothing`; the Managed Launcher (`arcctl launch`) in `arc-cli --test managed_launcher` `r_001_launcher_runs_the_agent_once_under_the_declared_vendor_and_records_the_session`. Vendor as declared by the user. Cycle `phase-2-fallback-trust`. | governor-2026-11-13 |
| ADR-007 | Architecture decisions | GC: confirmed agent-owned disposable은 dirty 포함 삭제 | [§4.4, L319](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | SWP-010; SAFE-004, SAFE-005 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 2 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified` (`ownership_unverified`). | phase-3-owned-resources |
| ADR-008 | Architecture decisions | Delete fail-closed / non-destructive tool fail-open | [§4.4, L320](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | SAFE-010, SAFE-011; NFR-014, NFR-015 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-3 pass (cycle `phase-3-conversation-cache`): item 1 `arc-cli --test sweep_safety` `safe_010_safe_012_crashing_or_hanging_git_fails_the_delete_and_a_retry_rechecks` and `safe_010_unreadable_state_and_missing_identity_fail_closed`; item 2 GV-N14 (unchanged); item 3 the existing NFR-015 tests `arc-cli --test sweep_worktrees` `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified`, `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` and `arc-cli --test sweep_processes` `unowned_same_name_process_is_never_signalled`. Scope: only the Worktree delete runs the full `safety::validate` path (identity, `.git` marker, a bounded `git worktree list`, process activity); the browser, project, Docker, process, conversation and cache deletes record a per-attempt revalidation on their own existing checks. | phase-3-conversation-cache |
| ADR-009 | Architecture decisions | 브라우저 개인 프로필·원격 데이터는 GC 대상 아님 | [§4.4, L321](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | SWP-008; SAFE-003 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): item 1 the existing `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`; item 2 `arc-cli --test sweep_conversations` `privacy::safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token` (the local copies of remote account data are neither read into storage, changed nor removed; the only resource the pass touched is the hook-observed record). | phase-3-conversation-cache |
| ADR-010 | Architecture decisions | LLM 호출 없이 온라인 학습 및 규칙·통계 구현 | [§4.4, L322](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | POL-002, POL-005, POL-011 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) item 1: `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope`, `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window` and `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0`; item 2: `learning_isolation::learning_dependency_closure_has_no_network_tls_or_ml_runtime` and `learning_isolation::learning_modules_use_no_network_process_or_model_calls`. | phase-4-self-tuning |
| ADR-011 | Architecture decisions | ARC GUI 코드 스택은 Bun, TS7, React19, Tailwind4, basecn, Phosphor, Biome | [§4.4, L323](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | DEC-006, DEC-007, DEC-008, DEC-009 | Phase 0 | Complete | Complete | [TypeScript check](.arc-verify/governor/integration.json#/task8/checks/desktop-typecheck); [Biome check](.arc-verify/governor/integration.json#/task8/checks/desktop-lint); [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions); [pinned desktop stack](apps/desktop/package.json). | governor-2026-11-13 |
| ADR-012 | Architecture decisions | OS 수준 hard resource limit은 플랫폼 별 지원될 때만 광고 | [§4.4, L324](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | NFR-017; §18.2 | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1-2: `power_capability::adr_012_status_json_advertises_macos_resource_controls_and_the_native_power_sample` (macOS: hard RAM and hard process-group limits `unsupported`, process-group control `partial`, admission/priority `supported`; `status --json` equals `daemon status --json`) and `arc-daemon` `connection::install_release_dispatch::power::tests::no_platform_advertises_a_hard_limit_and_macos_is_partial_and_supported`; item 3: `meter.test.ts` "Resource controls and power hold (ADR-012, NFR-028)"; item 4: `arc-ipc` `resource_control::tests::the_reply_names_every_control_and_never_a_partial_hard_limit`. Remaining: 5 (EXTERNAL: Windows Job Object and Linux cgroup v2 values). | phase-5-install-release |
| ADR-013 | Architecture decisions | 마켓용 플러그인과 설치 동의가 필요한 로컬 Hook 관리 분리 | [§4.4, L325](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | VND-003, VND-008, VND-011; AT-PLG-02 | Phase 2 | Complete | Complete | [Items 1-2](closing.md#other-phase-2-rows) pass: item 1, for every marketplace package ARC generates at this snapshot (codex), in `arc-cli --test codex_package` `at_plg_02_codex_package_holds_only_documented_keys_and_no_local_hooks` and `at_plg_02_validator_rejects_an_injected_hooks_key_or_hooks_file`; item 2 in `arc-cli --test binary` `install_consent::vnd_008_notice_precedes_the_first_write_while_the_installer_waits_at_the_held_lock`, `install_consent::vnd_008_dry_run_prints_the_notice_and_writes_nothing`, `install_consent::vnd_008_system_global_and_managed_scopes_are_rejected`, `install_consent::vnd_008_no_install_dry_run_or_failed_install_writes_a_system_or_global_path` and `codex_package` `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one`. Cycle `phase-2-fallback-trust`. | governor-2026-11-13 |
| ADR-014 | Architecture decisions | 재시도/중복 Hook 이벤트는 idempotent 키로 처리 | [§4.4, L326](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | VND-009; TRF-004; AT-TRF-09 | Phase 1 | Complete | Complete | Both HOST cases of the [closing list](closing.md#remaining-phase-1-inventories) have named passing tests; case 2 is the AT-TRF-09 pair `hook_event_identity::at_trf_09_redelivered_claude_event_creates_one_job_and_one_permit` and `hook_event_identity::at_trf_09_redelivered_cursor_event_creates_one_job_and_one_permit`. Event key: domain-separated SHA-256 of adapter, session id, tool call id and phase, unique on `job_lifecycle.event_key` (migration 0008). | phase-1-resilience-2026-11-22 |
| ADR-015 | Architecture decisions | 사용자 등록 폴더는 Ownership Evidence Graph의 `A/Declared` 증거로 취급; 삭제 대상은 gitignore ∩ 알려진 경로 카탈로그 교집합만 | [§4.4, L327](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | SWP-026, SWP-028, SWP-029, SWP-031 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-2 pass: `sweep_project` `scan::at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else`, `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`. | phase-3-sweep-foundation |
| ADR-016 | Architecture decisions | Docker 스윕은 로컬 엔진 전용, Docker CLI/Engine API 호환 검사 통과 시에만 활성, 이름 있는 볼륨은 자동 삭제 대상 아님 | [§4.4, L328](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | SWP-032, SWP-034; AT-SWP-20 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `sweep_docker` `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable`, `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`; `sweep_docker_cadence` `cadence::swp_032_a_failing_system_df_makes_docker_unavailable_and_nothing_is_swept`. | phase-3-sweep-foundation |
| ADR-017 | Architecture decisions | 외부 사용 통계는 Aptabase 이벤트 모델(이벤트명 + 집계 속성)로 데몬이 전송; WebView 직접 전송 금지, 오프라인 큐, 토글 OFF 시 즉시 중단·큐 폐기 | [§4.4, L329](ARC_SRS_2026-11-06.md#44-핵심-architecture-decision-records) | SAFE-009; NFR-013; AT-SWP-21 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-6 pass: `sweep_telemetry_producers` `producers::project_passes_record_one_sweep_completed_each_from_the_cadence_and_from_run`, `producers::an_unavailable_docker_records_one_sweep_unavailable_per_verdict_change`, `producers::an_unconfigured_docker_records_no_sweep_event`; `sweep_telemetry` `acceptance::*`; `sweep_telemetry_boundary` `boundary::*`; `arc-daemon` `sweep::telemetry::https::tests::off_during_a_pending_write_writes_nothing_more`; `lifecycle.test.ts` first-run cases. Remaining EXTERNAL: items 7-8 (Aptabase provisioning; live delivery). | phase-3-sweep-foundation |

### Metric definitions

| Catalog ID | Catalog | SRS declaration | Source | Related IDs | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| MET-001 | Metric definitions | host.cpu.utilization · % · host 전체 평균, 샘플 간 시간 | [§10.2, L1019](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-001 | Phase 1 | Complete | Complete | `meter_readings::met_host_cpu_memory_and_swap_values_agree_with_os_readings`: built `arcctl meter snapshot --json` from a real daemon gives an Available percent in 0 to 100 after the daemon's later samples, whose busy and idle shares fit the test's own host tick counts over a containing window. Tolerance and deviation in the [closing list](closing.md#remaining-phase-1-inventories); Actor-measured, 5 runs, one macOS arm64 host, debug build. | phase-1-resilience-2026-11-22 |
| MET-002 | Metric definitions | proc.cpu.utilization · core-% · 멀티코어에서 100% 초과 가능 | [§10.2, L1020](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-003 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`: `resource_samples.cpu_core_percent` per process equals CPU-time growth over the wall interval of consecutive samples, 100 = one core. | phase-1-meter-policy-2026-11-22 |
| MET-003 | Metric definitions | job.cpu.core_seconds · core·s · 사용자/시스템 누적 CPU 시간 차이 | [§10.2, L1021](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-003; AT-MTR-01 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`: `unwaited_cpu_core_seconds` holds the unwaited grandchild's sampled CPU, and the job total exceeds the waited rusage. | phase-1-meter-policy-2026-11-22 |
| MET-004 | Metric definitions | proc.memory.rss_bytes · bytes · RSS 합계는 공유 메모리 중복 가능 | [§10.2, L1022](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-002, MTR-003 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`: per-process `rss_bytes` of the root and the memory-holding grandchild; a grandchild row reads at least the 48 MiB it holds. | phase-1-meter-policy-2026-11-22 |
| MET-005 | Metric definitions | job.memory.peak_bytes · bytes · Job Object/cgroup 등 그룹 계측 우선 | [§10.2, L1023](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-003 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`. `process_tree.memory_peak_bytes` is the highest RSS summed over one sample of the job, at least the grandchild's RSS reading and at least the 48 MiB it holds. built `arcctl exec`, a real daemon and an offline compiled process-tree fixture. | phase-1-meter-policy-2026-11-22 |
| MET-006 | Metric definitions | host.memory.available_bytes · bytes · OS 정보 기준 | [§10.2, L1024](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-001; POL-003 | Phase 1 | Complete | Complete | `meter_readings::met_host_cpu_memory_and_swap_values_agree_with_os_readings`: the Available byte value lies inside the test's own OS readings before and after the sample within 64 MiB and below physical memory. Figures in the [closing list](closing.md#remaining-phase-1-inventories); Actor-measured, 5 runs, one macOS arm64 host, debug build. | phase-1-resilience-2026-11-22 |
| MET-007 | Metric definitions | host.memory.pressure · enum/score · OS별 PSI/memory pressure | [§10.2, L1025](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-001; POL-003 | Phase 1 | Blocked | Blocked | Blocked on an external condition (owner ruling, 2026-12-08). [synchronized observations](.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence); [actual macOS SystemSource observations](.arc-verify/governor/integration.json#/nativeAcceptance/actualSystemSourceSmoke); actual Normal sampler plus explicitly injected Critical; full platform/group/metric-catalog acceptance is not established. Remaining: [item 2](closing.md#remaining-phase-1-inventories) (EXTERNAL: a Warning or Critical level raised by the OS itself); not run or claimed. | partial-reclassification-2026-12-08 |
| MET-008 | Metric definitions | host.swap.used_bytes · bytes · 하드 스왑 압박 지표 | [§10.2, L1026](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-001; POL-003 | Phase 1 | Complete | Complete | `meter_readings::met_host_cpu_memory_and_swap_values_agree_with_os_readings`: the Available byte value lies inside the test's own swap readings before and after the sample within 16 MiB and below total swap. Figures in the [closing list](closing.md#remaining-phase-1-inventories); Actor-measured, 5 runs, one macOS arm64 host, debug build. | phase-1-resilience-2026-11-22 |
| MET-009 | Metric definitions | proc.io.read_bytes · bytes · OS 제공 가능할 때 | [§10.2, L1027](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-009 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`. Per-process `disk_read_bytes`, summed into `process_tree.disk_read_bytes`; the grandchild's reading and the report are each at least the 4 MiB it read back uncached. built `arcctl exec`, a real daemon and an offline compiled process-tree fixture. | phase-1-meter-policy-2026-11-22 |
| MET-010 | Metric definitions | proc.io.write_bytes · bytes · 파일 쓰기와 page cache 의미를 명시 | [§10.2, L1028](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-009; AT-MTR-02 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test: `job_process_meter::mtr_002_unwaited_grandchild_cpu_memory_and_io_are_attributed_to_the_job`. Per-process `disk_write_bytes`; the grandchild's reading is at least the bytes it wrote. built `arcctl exec`, a real daemon and an offline compiled process-tree fixture. | phase-1-meter-policy-2026-11-22 |
| MET-011 | Metric definitions | worktree.disk.footprint_bytes · bytes · 파일 실제 점유량 / 크기 구분 | [§10.2, L1029](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-010; AT-MTR-02 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `metrics_report_allocated_bytes_apart_from_logical_size_and_count_each_removal_once`: `worktree.disk.footprint_bytes` equals the measured allocated bytes of the agent Worktrees; a 64 MiB sparse file adds only its allocated blocks; user and main worktrees add nothing. | phase-3-owned-resources |
| MET-012 | Metric definitions | browser.profile.footprint_bytes · bytes · agent-owned profile만 | [§10.2, L1030](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-010 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`: `browser.profile.footprint_bytes` equals the agent profile only; the personal megabyte and the reused folder add nothing. | phase-3-owned-resources |
| MET-013 | Metric definitions | job.duration_ms · ms · 실제 실행 경과 시간 | [§10.2, L1031](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-003, MTR-005 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs`: `job.duration_ms` equals the recorded `run_elapsed` of each job's Meter report; an unrecorded best-effort report reads `null` with `no_recorded_report`, and at least one report is required. | phase-1-meter-policy-2026-11-22 |
| MET-014 | Metric definitions | job.queue_wait_ms · ms · QUEUED → RESERVED | [§10.2, L1032](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-005 | Phase 1 | Complete | Complete | [GV-N04](.arc-verify/governor/integration.json#/nativeAcceptance/cases/3); [synchronized observations](.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence); B queue wait is 0.918 s while new paused jobs are 0 s; scheduled recovery waits remain separate from running duration. | governor-2026-11-13 |
| MET-015 | Metric definitions | job.count · count · 클래스/성공/실패별 | [§10.2, L1033](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-004 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs`: `job.count` `by_class_outcome`, local and remote, equals the SQLite recompute. | phase-1-meter-policy-2026-11-22 |
| MET-016 | Metric definitions | traffic.permits.active · count · 허용된 실행 작업 수 | [§10.2, L1034](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | TRF-004; NFR-009 | Phase 1 | Complete | Complete | [GV-N04](.arc-verify/governor/integration.json#/nativeAcceptance/cases/3); [synchronized observations](.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence); active permit count is one around pause and zero at end; three scheduled permit rows are RELEASED and paused B/C/D add none. | governor-2026-11-13 |
| MET-017 | Metric definitions | traffic.queue.depth · count · 큐에 있는 실행 요청 | [§10.2, L1035](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | TRF-001; MTR-005 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test; case 2 is `usage_summary::met_017_snapshot_reports_traffic_queue_depth_while_build_permit_is_held`: `arcctl meter snapshot --json` reports `traffic.queue_depth` 2 while a held Build permit keeps two requests QUEUED, equal to SQLite, then 0. | phase-1-meter-policy-2026-11-22 |
| MET-018 | Metric definitions | gc.candidates.count · count · 후보 수 | [§10.2, L1036](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | SWP-001 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#met-018--gccandidatescount-l1036) Item 1 passes: `arc-cli --test sweep_headless` `journey::headless_sweeper_journey_and_candidate_count` (`gc.candidates.count` equals the exact Project and Docker candidate set of the fixture scans, including protected and scan-only candidates, independent of `--limit`; deleted and historical ledger rows are not counted). | phase-3-headless-sweeper |
| MET-019 | Metric definitions | gc.reclaimed.allocated_bytes · bytes · 전후 실측/재검증 | [§10.2, L1037](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-012; SWP-020 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_safety` `met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not` (measured before/after allocated bytes of a real Worktree delete; a scan-only and a switch-OFF candidate add nothing) and `docker::swp_020_docker_image_delete_is_an_estimate_and_not_a_measured_reclaim` (estimated Docker bytes never counted); the conversation and cache kinds' measured reclaims are counted in `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` and `arc-cli --test sweep_caches` `swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept`. | phase-3-conversation-cache |
| MET-020 | Metric definitions | gc.process.terminated · count · 확인된 고아 종료 수 | [§10.2, L1038](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | SWP-005 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#met-020--gcprocessterminated-l1038) Item 1 passes: `arc-daemon --test managed_exec` `reaper_metric::confirmed_orphan_termination_metric_survives_restart` (built `arcctl sweep metrics --json`: baseline for a protected child and an unconfirmed signal, +1 after the wrapper records the exit and the Reaper persists `RECLAIMED/TERMINATION_CONFIRMED`, unchanged over repeated passes and a daemon restart). | phase-3-headless-sweeper |
| MET-021 | Metric definitions | gc.worktree.removed · count · Git Worktree 회수 수 | [§10.2, L1039](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | SWP-009, SWP-010 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_worktrees` `metrics_report_allocated_bytes_apart_from_logical_size_and_count_each_removal_once`: `gc.worktree.removed` goes 0, 1, 1, 2 across two removals and a pass that removes nothing; a user Worktree and the main worktree never count. | phase-3-owned-resources |
| MET-022 | Metric definitions | gc.browser.removed · count · 전용 브라우저·프로필 수 | [§10.2, L1040](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | SWP-007 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Item 1 passes (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`: `gc.browser.removed` is 1 after the one agent removal and stays 1 on the next pass; the personal profile never counts. | phase-3-owned-resources |
| MET-023 | Metric definitions | gc.conversation.removed · count · 로컬 채팅 기록 삭제 수 | [§10.2, L1041](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | SWP-014 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Item 1 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_conversations` `at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive` (counts the deleted record once; a later pass adds nothing) and `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record` (a switch-OFF candidate is not counted; counted once when deleted). | phase-3-conversation-cache |
| MET-024 | Metric definitions | arc.daemon.cpu.core_seconds · core·s · 자기 비용 측정 | [§10.2, L1042](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-006; NFR-001 | Phase 1 | Complete | Complete | Both HOST cases of the [closing list](closing.md#remaining-phase-1-inventories) have named passing tests; case 2 is `meter_readings::met_daemon_cpu_seconds_and_peak_memory_agree_with_os_readings`: the reported core-seconds never decrease and lie between `proc_pidinfo` CPU times of the daemon process read before and after each sample. Actor-measured, 5 runs, one macOS arm64 host, debug build. | phase-1-resilience-2026-11-22 |
| MET-025 | Metric definitions | arc.daemon.memory.peak_bytes · bytes · 자기 비용 측정 | [§10.2, L1043](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-006; NFR-002 | Phase 1 | Complete | Complete | Both HOST cases of the [closing list](closing.md#remaining-phase-1-inventories) have named passing tests; case 2 is `meter_readings::met_daemon_cpu_seconds_and_peak_memory_agree_with_os_readings`: the reported peak is never below the reported RSS, never decreases and never exceeds the `wait4` lifetime peak of the daemon process. Actor-measured, 5 runs, one macOS arm64 host, debug build. | phase-1-resilience-2026-11-22 |
| MET-026 | Metric definitions | arc.hook.overhead_ms · ms · Hook 성능 | [§10.2, L1044](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | NFR-003 | Phase 1 | Complete | Complete | Every HOST case of the [closing list](closing.md#remaining-phase-1-inventories) has a named passing production-path test: `usage_summary::mtr_004_vendor_project_and_period_summaries_match_recorded_jobs`. The installed hook's own measured `arc.hook.overhead_ms` is stored on the Claude Code and Cursor jobs, non-negative, and absent for the direct and gh jobs. Not the NFR-003 end-to-end figure. | phase-1-meter-policy-2026-11-22 |
| MET-027 | Metric definitions | attribution.unattributed_ratio · % · 귀속 정확성 투명하게 공개 | [§10.2, L1045](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | MTR-007, MTR-015; NFR-012 | Phase 1 | Complete | Complete | `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` compares the native-process ratio against its own snapshot totals. | phase-1-attribution-2026-11-23 |
| MET-028 | Metric definitions | policy.prediction.error · %/bytes · 실제/예상 비용 차이 | [§10.2, L1046](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | POL-006, POL-007 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-3 pass in `policy_learning::l1_cost_model_learning_off_and_the_safety_envelope` (phase `verify`: bytes and percent per job through `arcctl policy learning --json`, unknowns `null`) and `learning_stats::tests::prediction_errors_are_actual_minus_predicted_and_unknowns_stay_null`. `policy_fair_turn::a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence` verifies the typed error reports the learned basis and original P95 for the fair-turn grant. | phase-4-self-tuning |
| MET-029 | Metric definitions | interactive.response.latency_ms · ms · 검증 가능한 proxy workload로 측정 | [§10.2, L1047](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | G-04; NFR-006 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `bench_responsiveness::bench_on_off_reports_exact_completions_and_records_latency_samples_in_ms` (fixed-interval `arcctl` probe; exact count of finite, non-negative ms samples per arm recorded through the daemon's SQLite writer and served by the typed `arcctl metrics responsiveness` read with P50/P95) and `bench_responsiveness::seam_schema_21_and_the_on_arm_route_runs_a_workload_once_with_its_exit_code`. | phase-4-closeout |
| MET-030 | Metric definitions | gc.skipped.protected · count · 잘못된 삭제 방지 관찰 | [§10.2, L1048](ARC_SRS_2026-11-06.md#102-측정-지표-정의) | NFR-008; SAFE-002 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_safety` `met_030_each_protected_skip_counts_once_and_a_proceeding_delete_does_not` (unverified owner, main worktree, active process and too recent each add one; the proceeding delete adds none, on every pass); `arc-cli --test sweep_conversations` `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record` (`gc.skipped.protected` rises by exactly the pass's 4 protected conversation skips, the active session's `owner session active` row among them, and the 2 proceeding deletes add none); `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics` (the scan adds exactly 2: the `personal browser profile` and the reused folder's `ownership_unverified`). | phase-3-conversation-cache |

### Risk register

| Catalog ID | Catalog | SRS declaration | Source | Related IDs | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| R-001 | Risk register | 벤더 Hook에서 명령 변경 불가 · 강제 스케줄링 범위 축소 · Guard + Managed Launcher + Observe 등급 별도 구현 | [§25, L3382](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | VND-004; ADR-006 | Phase 2 | Complete | Complete | [Items 1-3](closing.md#other-phase-2-rows) pass: Observe in `at_plg_04_every_downgraded_vendor_is_observe_on_the_cli_and_never_rewrite_or_managed`; Guard in `arc-cli --test guard_grade` (six named tests, including `install::adr_006_guard_default_cursor_install_is_byte_identical_to_the_pre_guard_installer`); Managed Launcher in `arc-cli --test managed_launcher` `r_001_launcher_runs_the_agent_once_under_the_declared_vendor_and_records_the_session`, `r_001_launcher_forwards_a_signal_and_preserves_the_signal_status`, `r_001_launcher_refuses_an_unknown_vendor_with_the_valid_list` and `r_001_launcher_spawns_once_when_the_daemon_is_unreachable`, with Proven attribution of the launched tree under the vendor the user declared (`attribution::roots_tests::only_a_declared_launch_registration_is_a_lifecycle_root`). Cycle `phase-2-fallback-trust`. | governor-2026-11-13 |
| R-002 | Risk register | Codex 공개 마켓 Hook 제한 · 스토어-설치 단일 경로 불가 · 공개 패키지와 사용자 승인 로컬 통합 분리 | [§25, L3383](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | VND-003; AT-PLG-02 | Phase 2 | Blocked | Blocked | [Item 1](closing.md#other-phase-2-rows) passes in `arc-cli --test codex_package` `r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one` and `at_plg_02_codex_package_holds_only_documented_keys_and_no_local_hooks`. Blocked: item 2, a real Codex marketplace submission, is EXTERNAL; nothing was submitted. Cycle `phase-2-fallback-trust`. | governor-2026-11-13 |
| R-003 | Risk register | Hook timeout / fail-open · wrapper 진입 실패 가능 · 짧은 Hook 응답, 관리형 프로세스에서 큐 대기 | [§25, L3384](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | TRF-007; NFR-003, NFR-014 | Phase 1 | Blocked | Blocked | [HOST cases 1 to 3](closing.md#remaining-phase-1-inventories) have named passing tests: the hook answers without waiting, also while the window is full (`nfr_003_installed_hook_bypass_p95_overhead_within_50_ms`, `at_trf_05_nested_hook_test_shares_the_root_test_permit`); the wait happens in the managed process the hook returned (`closing_exec::stages::mixed_bun_stages_via_hook`, `local_container_buildx_via_hook_exec`); a failed hook or an unreachable daemon blocks nothing (`at_trf_06_installed_hook_cargo_test_fails_open_exactly_once`). Case 4, a queued wait observed against a live vendor's tool timeout, is external and was not run or claimed. | phase-1-entry-2026-11-22 |
| R-004 | Risk register | OS 자원 제어 차이 · hard cap 제공 범위 차이 · OS backend + Capability Matrix + admission fallback | [§25, L3385](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | NFR-017; ADR-012 | Phase 0 | Blocked | Blocked | [two_real_builds_queue_fifo_and_bypass_remote_and_unknown_while_full](../../crates/arc-daemon/tests/traffic_cli/measurement.rs) is the macOS admission fallback: with no OS hard cap, admission holds the second real build at zero launches until the first releases. The remaining case is external: Windows and Linux capability and hard-limit behavior, not run or claimed. See [closing](closing.md#phase-1-entry-assessment). | phase-1-entry-2026-11-22 |
| R-005 | Risk register | CPU/Memory 계측 편차 · 숫자 오해 · 정의·OS quality flag·unattributed 표시 | [§25, L3386](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | MTR-015; NFR-012 | Phase 1 | Complete | Complete | `process_attribution::native_process_attribution_separates_proven_estimated_and_unattributed` observes Unattributed; `meter_quality::meter_quality_footprint_sessions_and_rollups_use_production_paths` checks individual CPU, memory, I/O and disk-written quality flags. | phase-1-attribution-2026-11-23 |
| R-006 | Risk register | 원격 Docker Build 오분류 · 원격 CI 잘못 제어 · Builder endpoint 판정, 불명 시 observe | [§25, L3387](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | DET-011; AT-TRF-04 | Phase 2 | Complete | Complete | [Items 1-3](closing.md#r-006--remote-docker-build-misclassification) map to existing `managed_exec` tests that passed in earlier runner checks: a local endpoint is admitted to local Build (`local_container::local_container_docker_build_via_exec`, `local_container_buildx_via_exec`); a remote builder bypasses the held local Build permit (`held::gh_and_buildx_same_execution_bypass_held_permit_and_buildx_cli_is_metered`, `capture_endpoints::held::selected_remote_buildx_bypasses_held_build_permit_and_runs_once`); an unknown endpoint is observed (`closing_locality::forwarded_docker_socket_is_not_contacted_or_treated_as_local`, `docker_local_listener_controls_use_both_production_routes_and_admission`, `local_container::local_container_other_endpoints_unchanged`). DET-011's blocked WSL item is excluded. Item 4 is EXTERNAL. | phase-2-vendor-catalogue-2026-11-26 |
| R-007 | Risk register | PID 재사용 · 정상 프로세스 종료 위험 · PID+start time+handle 재검증 | [§25, L3388](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | SWP-006; SAFE-014; AT-SWP-14 | Phase 0 | Complete | Complete | [Both numbered HOST cases](closing.md#r-007--pid-reuse) pass: `reaper_safety::managed_route_tracks_owned_child` (PID, start-time and boot evidence; a record one tick earlier is a mismatch), `stale_recorded_identity_keeps_live_child_alive` and `revalidation_precedes_every_signal` in [reaper_safety](../../crates/arc-daemon/tests/managed_exec/reaper_safety.rs), over the wrapper gate tests in [reaper_action_tests](../../crates/arc-cli/src/exec/signals/reaper_action_tests.rs). A live child paired with a stale record stays alive; this is stale-identity behaviour, not an observed OS PID reuse. AT-SWP-14 stays Pending. | phase-0-reaper-safety-2026-11-21 |
| R-008 | Risk register | 개인 브라우저 프로필 혼동 · 심각한 데이터 삭제 · dedicated profile provenance + personal root 보호 | [§25, L3389](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | SWP-008; SAFE-003 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): `arc-cli --test sweep_browsers` `at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics`: a reused folder no command created is UNKNOWN, `unverified` and `ownership_unverified`; the personal root is class `personal`, protected `personal browser profile`, never deleted. | phase-3-owned-resources |
| R-009 | Risk register | Dirty Worktree 강제 삭제 · 사용자 작업 손실 가능 · **소유권 확인된 disposable만**, main/user-owned 제외 | [§25, L3390](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | SWP-010; SAFE-004, SAFE-005 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows`; item 2 `at_swp_06_user_made_worktree_is_kept_as_ownership_unverified` and `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`. | phase-3-owned-resources |
| R-010 | Risk register | Conversation 포맷 변경 · 세션 DB 손상 · 공식 API 우선, 버전별 포맷 검사/compat tests | [§25, L3391](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | SWP-014; VND-013 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, official vendor APIs and real vendor session data) remains. Items 1-2 `arc-cli --test sweep_conversations` `guards::dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record`: a record in an unknown fixture format (`unsupported format`) and a SQLite file at the record path (`not a standalone file`) are kept and stay inventory only, while the Claude Code 1.x and 2.x fixture versions are recognised (`claude-code.jsonl.1`); with `arc-daemon` `sweep::conversation::format::tests::only_a_claude_code_v1_or_v2_jsonl_record_is_supported`. | phase-3-conversation-cache |
| R-011 | Risk register | GC TOCTOU · 사용 중 자원 삭제 · 삭제 직전 identity/lease 재검증 | [§25, L3392](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | SWP-012; SAFE-006, SAFE-012 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-owned-resources`): item 1 `arc-cli --test sweep_worktrees` `at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed` (a lease added after the claim is caught `shared lease`; swapped paths `path changed`); item 2 the existing registered-root identity re-check tests `arc-cli --test sweep_project` `protection::swp030_a_root_symlink_swapped_after_the_scan_is_never_deleted` and `protection::swp030_restart_refuses_changed_identity_and_finishes_unchanged_identity`. | phase-3-owned-resources |
| R-012 | Risk register | Shared dependency cache · 재빌드 증가 · 캐시 재사용 예측, shared cache 기본 OFF | [§25, L3393](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | SWP-015, SWP-022; POL-009 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`): `arc-cli --test sweep_caches` `swp_015_r_012_cache_switch_off_keeps_and_shared_caches_need_their_own_switch`: a shared dependency cache stays protected `sweeper.shared_cache off` by default; with that switch ON only the tracked build's own `node_modules` is removed, never an unowned one. | phase-3-conversation-cache |
| R-013 | Risk register | 학습 정책 불안정 · 계속 Window 진동/지연 · 히스테리시스·confidence bound·safe fallback | [§25, L3394](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | POL-005, POL-007 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1, 2 and 4 pass in `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0` (item 1: Normal, Warning, Normal samples on one Test signature leave exactly one step and one `window_grown` audit) and item 3 in `policy_adaptive::at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window`, with `learning::adaptive::tests::hysteresis_confidence_and_bounds_gate_each_single_step`. | phase-4-self-tuning |
| R-014 | Risk register | SQLite writer 병목 · 이벤트 드랍/Queue 지연 · single writer, event coalescing, rollups | [§25, L3395](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | MTR-014; NFR-023, NFR-027 | Phase 1 | Complete | Complete | The [closing list](closing.md#remaining-phase-1-inventories) retains the backlog test. Item 2: `traffic_policy::r_014_slow_consumer_coalesces_latest_and_retains_audit`; item 3: `traffic_policy::r_014_scheduled_rollups_progress_during_sustained_load`. The latter rolls 42,000 rows over three bounded passes with admitted requests continuously outstanding, verifies minute/hour/day aggregates and durable audit events, and observes client progress. | phase-1-hook-disk-writer-2026-11-24 |
| R-015 | Risk register | Tray WebView 높은 RAM · 제품 목적 위반 · native tray와 창 lazy loading 분리 | [§25, L3396](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | NFR-011 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: the existing Governor desktop checks; item 2: `tray_resources::measure::built_desktop_starts_tray_only_with_zero_webview_windows_and_measured_rss` (native tray without a window at startup; tray RSS measured) and `lifecycle_support::window::lazy_window_is_created_on_open_destroyed_on_close_and_reopened_as_one` (window created only on open; persisted tray labels; headless, it does not prove destroy-on-close or a fresh reopen). Completion rests on the built-binary measurement (measured on the runner fixture) and on `"create": false` with the `TauriShell` create-on-open and destroy-on-close code path. | phase-4-closeout |
| R-016 | Risk register | 악성 Plugin/Hook · 임의 삭제/비밀 탈취 · IPC ACL, trust review, operations capability | [§25, L3397](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | SAFE-007; VND-008 | Phase 2 | Complete | Complete | [Items 1-3](closing.md#other-phase-2-rows) pass: item 1 in `arc-daemon --test managed_exec` `current_user_ownership::built_cli_current_user_socket_and_job_ownership`; item 2 in `arc-cli --test plugin_trust` `review::r_016_trust_review_*` (binary and settings path review, SHA-256 in the notice, `UNTRUSTED_ADAPTER` refusal with zero bytes written, `adapter_installations` record); item 3 in `plugin_trust` `operations::r_016_operations_*` and `identity_bytes::r_016_operations_*` for the four destructive operations `plugins.switch.v1.set`, `policy.set_switch`, `daemon.pause` and `daemon.resume`. The identity is declared, not OS-attested; undeclared and protocol-1 peers are the trusted CLI. Cycle `phase-2-fallback-trust`. | governor-2026-11-13 |
| R-017 | Risk register | Vendor Marketplace 정책 변경 · 배포 불가 · 공식 경로/대체 local install maintained | [§25, L3398](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | VND-011; G-10 | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1 and 3: `release_integrity::routes::plugins_list_serves_install_routes_for_all_eleven_vendors` and `connection::plugins_dispatch::assembly::descriptors::install_routes::tests::every_vendor_has_a_local_fallback_and_cited_official_routes_only`; item 2: `release_integrity::routes::local_fallback_installs_and_uninstalls_offline_with_a_byte_exact_undo`. Remaining: 4 (EXTERNAL: an actual marketplace policy change or refusal). | phase-5-install-release |
| R-018 | Risk register | Tauri/TS7 컴파일 호환성 · UI 배포 차질 · Bun lock + multi-OS build smoke + version pin | [§25, L3399](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | ADR-011; NFR-017 | Phase 0 | Blocked | Blocked | Blocked: [closing list](closing.md#remaining-phase-0-inventories) item 1: [TypeScript check](.arc-verify/governor/integration.json#/task8/checks/desktop-typecheck) and the generated Rust/TS agreement; item 2 (native no-bundle build smoke): `arc-desktop --test tray_resources` `measure::built_desktop_starts_tray_only_with_zero_webview_windows_and_measured_rss` launches the cargo-built native `arc-desktop` binary tray-only in a temporary HOME. Remaining: 3 (EXTERNAL: multi-OS smoke). | switch-catalogue |
| R-019 | Risk register | 설치 권한 승인 부족 · 프로세스 관찰 범위 축소 · 최소 권한 모드 제공, 명확한 UI 경고 | [§25, L3400](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | DEC-023; VND-008 | Phase 5 | Blocked | Blocked | Blocked: [closing list](closing.md#phase-5-stable-release) items 1-3: `setup_lifecycle::r_019_least_privilege_for_the_flag_and_a_refusing_launchctl_and_a_failed_bootout_rerun` (`--no-login-service` and a refusing launchctl stub; `setup status --json` and `status --json` report `least_privilege`, the reduced `login_service` and the recovery command); item 4: `lifecycle.test.ts` "least-privilege banner (R-019)" (en and ko). Remaining: 5 (EXTERNAL: a real login and a real launchd refusal on the account). | phase-5-install-release |
| R-020 | Risk register | 과도한 GC 스캔 I/O · 개발 환경 느려짐 · incremental inventory, throttled background GC | [§25, L3401](ARC_SRS_2026-11-06.md#25-위험제약대응-책임) | SWP-019; NFR-001 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-3-rows) Items 1-2 pass (cycle `phase-3-conversation-cache`); only item 3 (EXTERNAL, measured slowdown on a real user workload) remains. Item 1 `arc-cli --test sweep_caches` `pressure::r_020_repeated_scans_reuse_the_inventory_and_rewalk_only_a_changed_scope` (walk counters show a repeated scan re-walks only a changed scope); item 2 `pressure::swp_019_r_020_background_pass_yields_to_a_queued_foreground_job_and_keeps_its_budget`. | phase-3-conversation-cache |

## Governor clauses without standalone requirement IDs

These source-clause mappings preserve the complete §7.3 obligation. The row descriptions are source references, not new SRS IDs. Cycle `switch-catalogue` closes master control over new destructive GC for every Sweeper kind (L624) and admission on every user entry route (L622), and moves the installed-hook pass-through (L625) to Blocked on Windows and Linux only.

| Source clause | Mapped obligations/cases | Phase | Status | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- |
| [§7.3 · L622 · stop new Build/Test/Lint admission/queue](ARC_SRS_2026-11-06.md#73-governor-off-스위치) | TRF-001, TRF-002, POL-003; GV-N02, GV-N03, GV-N06 | Phase 1 | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) items 1-2: `arc-cli --test binary` `switch_catalogue::lane_a_switches_on_the_user_job_path` case `governor_off::l622_governor_off_admits_and_queues_no_build_test_or_lint_job_on_any_route` (Build, Test and Lint on `arcctl exec`, `hook-exec` and the installed Claude Code/Codex hook: no queue hold or permit; on the hook route `Rig::tool_call` counts stub starts across the whole tool call: the hook starts none, the command it leaves starts once, equal in argv, cwd, environment, streams and exit status to a run without ARC; the holder keeps its ACTIVE permit). QA B1 repaired by task-2. | switch-catalogue |
| [§7.3 · L623 · preserve running managed work](ARC_SRS_2026-11-06.md#73-governor-off-스위치) | TRF-007; GV-N02, GV-N04 | Phase 1 | Complete | [GV-N02](.arc-verify/governor/integration.json#/nativeAcceptance/cases/1); [synchronized observations](.arc-verify/governor/integration.json#/nativeAcceptance/primarySequence); native A survives pause and B completion; its existing permit is released on its actual outcome. | governor-2026-11-13 |
| [§7.3 · L624 · global OFF stops new destructive GC](ARC_SRS_2026-11-06.md#73-governor-off-스위치) | SAFE-013; SWP-017 | Phase 3 | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) items 1-4: `arc-daemon --test sweep_global_off` `cleanup_master::master_kinds::l624_master_off_holds_every_remaining_kind_and_cleanup_summaries_follow_their_switch` (browser, process, conversation, container artifact) and `cleanup_master::master_kinds::l624_master_off_keeps_an_inactive_owned_cache_and_on_removes_it` (cache): with the Governor committed OFF no `gc.delete.started` row, no DELETING row, nothing deleted or signalled; after ON the next pass deletes. Project, Docker and Worktree: SAFE-013 `global_off_blocks_project_and_docker_starts`, `sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`. | switch-catalogue |
| [§7.3 · L625 · minimal plugin forwarding/original command passthrough](ARC_SRS_2026-11-06.md#73-governor-off-스위치) | VND-007, TRF-005; GV-N14 | Phase 2 | Blocked | Blocked: [closing list](closing.md#outcomes-wave-3-integration) items 1-2: `arc-cli --test binary` `switch_catalogue::lane_a_switches_on_the_user_job_path` case `governor_off::l625_governor_off_installed_claude_code_and_codex_hooks_forward_nothing` (each plugin switch ON, the Governor committed OFF: the installed Claude Code and Codex hooks exit 0 with no output and change no ARC table; `Rig::tool_call` shows the hook starts nothing and the vendor command starts once, equal to a run without ARC; QA B1 repaired by task-2) and `arc-cli` `hooks::vendor_gate::tests::an_unadvertised_socket_is_never_queried_and_the_hook_proceeds`; per-vendor plugin-switch pass-through stays with VND-007. Remaining: 3 (EXTERNAL: Windows and Linux). | switch-catalogue |
| [§7.3 · L626 · GUI displays Paused](ARC_SRS_2026-11-06.md#73-governor-off-스위치) | G-09; GV-N13, GV-N15; G01, G02, G04 | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions); committed OFF renders Paused, unavailable is separate, and initial loading does not imply OFF. | governor-2026-11-13 |
| [§13.3 · daemon.pause/resume and policy.set_switch](ARC_SRS_2026-11-06.md#133-api-operation-목록) | TRF-004; GV-N01, GV-N07, GV-N12 | Phase 1 | Complete | [GV-N01](.arc-verify/governor/integration.json#/nativeAcceptance/cases/0); [GV-N07](.arc-verify/governor/integration.json#/nativeAcceptance/cases/6); [GV-N12](.arc-verify/governor/integration.json#/nativeAcceptance/cases/11); owner-authenticated aliases and one desired-state setter commit/read back through the existing writer. | governor-2026-11-13 |
| [§15.5 · governor.enabled master / default ON](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | G-09, SAFE-013; GV-N01, GV-N05 | Phase 1 | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) item 1: `governor_runtime` `default_noop_replay_conflict_rollback_and_historical_readback` (absent ON at revision 0); item 2: the `governor.enabled` toggle row items 2-4: `arc-cli --test binary` `switch_catalogue::lane_a_switches_on_the_user_job_path` cases `governor_off::l622_governor_off_admits_and_queues_no_build_test_or_lint_job_on_any_route` and `governor_off::l625_governor_off_installed_claude_code_and_codex_hooks_forward_nothing` (QA B1 repaired by task-2 with `Rig::tool_call`), and `arc-daemon --test sweep_global_off` `cleanup_master::master_kinds::l624_…` (both tests); item 3: `governor.test.ts` "Governor master switch" G02-G05 and `dashboard.test.ts` locked-policy tests. | switch-catalogue |
| [§15.7 · committed ACK / rejection / tab persistence](ARC_SRS_2026-11-06.md#157-gui-상태와-실시간-통신) | G-09; GV-N12, GV-N13, GV-N15; G03, G04, G05, G06, G07, G08, G09, G10, G11, G12, G13 | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions); [GV-N12](.arc-verify/governor/integration.json#/nativeAcceptance/cases/11); [GV-N13](.arc-verify/governor/integration.json#/nativeAcceptance/cases/12); confirmed rejection restores prior state, uncertain acknowledgment performs identity-aware readback, and pending intent survives navigation. | governor-2026-11-13 |

### All declared toggle keys

Every key in SRS §15.5 appears individually. These 30 keys use their actual dotted identifiers, not invented hyphen IDs, so they are a supplementary inventory rather than part of the validator's 104 formal catalogs. Cycle `switch-catalogue` implements and tests `meter.enabled`, `traffic.enabled`, `traffic.detect_build`, `traffic.detect_test`, `traffic.detect_lint`, `startup.daemon`, `startup.desktop` and `notifications.cleanup` as independent switches on the policy switch route, and closes `governor.enabled` at full master scope (admission, destructive GC and plugin forwarding).

| Toggle key | Source | UI label | SRS default | Full meaning | Phase | Status | Assessment | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `governor.enabled` | [§15.5, L2126](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Agent Resource Control | **ON** | 모든 제어 및 자동 정리의 master enable | Phase 1 | Complete | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) item 1: `governor_runtime` `default_noop_replay_conflict_rollback_and_historical_readback`, `traffic_policy` `pol_004_every_policy_change_writes_before_and_after_audit`, `governor.test.ts` "Governor master switch" G02-G05; item 2 (§7.3 L622) and item 4 (§7.3 L625 items 1-2): `arc-cli --test binary` `switch_catalogue::lane_a_switches_on_the_user_job_path` cases `governor_off::l622_governor_off_admits_and_queues_no_build_test_or_lint_job_on_any_route` and `governor_off::l625_governor_off_installed_claude_code_and_codex_hooks_forward_nothing` (on the installed-hook route `Rig::tool_call` asserts that the hook starts nothing and the command starts once, unchanged; QA B1 repaired by task-2); item 3 (§7.3 L624): `arc-daemon --test sweep_global_off` `cleanup_master::master_kinds::l624_master_off_holds_every_remaining_kind_and_cleanup_summaries_follow_their_switch` and `cleanup_master::master_kinds::l624_master_off_keeps_an_inactive_owned_cache_and_on_removes_it`. | switch-catalogue |
| `meter.enabled` | [§15.5, L2127](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Measure Agent Usage | **ON** | usage 계측/집계 | Phase 1 | Complete | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) item 1: `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`, `dashboard.test.ts` "switch catalogue keys" (acknowledge-then-commit, rollback with cause, no numeric input, locked policies stay text in both states); items 2, 5 and S4: `arc-cli --test setup_lifecycle` `login_items::meter::meter_enabled_off_pauses_job_readings_reports_and_learning_keeps_data_pressure_and_jobs_and_on_resumes` and `login_items::meter::meter_enabled_off_pauses_usage_rollups_and_keeps_raw_rows_then_on_rolls_them_up`; item 3: `arc-cli --test pressure_alerts` `meter_paused::meter_enabled_off_a_critical_reading_still_holds_a_new_job_and_normal_admits_it`; item 4: the first `setup_lifecycle` test (`arcctl meter measurement --json`), the bridge read and `meter.test.ts` "Meter measurement paused (meter.enabled)". | switch-catalogue |
| `traffic.enabled` | [§15.5, L2128](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Control Build & Test Traffic | **ON** | local job admission/queue | Phase 1 | Complete | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) item 1: `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`, `dashboard.test.ts` "switch catalogue keys" (acknowledge-then-commit, rollback with cause, no numeric input, locked policies stay text in both states); items 2-5 and S4: `arc-cli --test binary` `switch_catalogue::lane_a_switches_on_the_user_job_path` case `traffic::traffic_enabled_off_runs_build_test_and_lint_once_unqueued_and_on_restores_queueing` (Build and Lint through `arcctl exec`, Test through `hook-exec`) and `arc-storage` `jobs::traffic::catalogue_switch::tests::each_switch_withholds_admission_only_for_its_own_classes`. | switch-catalogue |
| `traffic.detect_build` | [§15.5, L2129](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Detect Builds | **ON** | Build 분류 | Phase 1 | Complete | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) item 1: `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`, `dashboard.test.ts` "switch catalogue keys" (acknowledge-then-commit, rollback with cause, no numeric input, locked policies stay text in both states); items 2-5 and S4: `arc-cli --test binary` `switch_catalogue::lane_a_switches_on_the_user_job_path` case `detect::each_detect_switch_records_only_its_class_unknown_observe_on_every_route` (UNKNOWN/OBSERVE `DETECTION_DISABLED_BY_SWITCH`, no queue entry or permit on `arcctl exec`, `hook-exec` and the installed Claude Code hook; `arcctl classify` after refinement; the other classes queue; ON restores) and `arc-cli` `exec::governor::admission::tests::only_an_uncommitted_unknown_bypass_of_a_new_enqueue_is_detection_disabled`. | switch-catalogue |
| `traffic.detect_test` | [§15.5, L2130](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Detect Tests | **ON** | Test 분류 | Phase 1 | Complete | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) item 1: `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`, `dashboard.test.ts` "switch catalogue keys" (acknowledge-then-commit, rollback with cause, no numeric input, locked policies stay text in both states); items 2-5 and S4: `arc-cli --test binary` `switch_catalogue::lane_a_switches_on_the_user_job_path` case `detect::each_detect_switch_records_only_its_class_unknown_observe_on_every_route` (UNKNOWN/OBSERVE `DETECTION_DISABLED_BY_SWITCH`, no queue entry or permit on `arcctl exec`, `hook-exec` and the installed Claude Code hook; `arcctl classify` after refinement; the other classes queue; ON restores) and `arc-cli` `exec::governor::admission::tests::only_an_uncommitted_unknown_bypass_of_a_new_enqueue_is_detection_disabled`. | switch-catalogue |
| `traffic.detect_lint` | [§15.5, L2131](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Detect Lint & Typecheck | **ON** | lint/typecheck 분류 | Phase 1 | Complete | Complete | Complete: [closing list](closing.md#outcomes-wave-3-integration) item 1: `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`, `dashboard.test.ts` "switch catalogue keys" (acknowledge-then-commit, rollback with cause, no numeric input, locked policies stay text in both states); items 2-5 and S4: `arc-cli --test binary` `switch_catalogue::lane_a_switches_on_the_user_job_path` case `detect::each_detect_switch_records_only_its_class_unknown_observe_on_every_route` (UNKNOWN/OBSERVE `DETECTION_DISABLED_BY_SWITCH`, no queue entry or permit on `arcctl exec`, `hook-exec` and the installed Claude Code hook; `arcctl classify` after refinement; the other classes queue; ON restores) and `arc-cli` `exec::governor::admission::tests::only_an_uncommitted_unknown_bypass_of_a_new_enqueue_is_detection_disabled`. | switch-catalogue |
| `traffic.adaptive` | [§15.5, L2132](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Adaptive Execution Windows | **ON** | 동적 동시성 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-3: `policy_adaptive::r013_one_step_per_interval_and_pol_007_regressions_return_to_l0` (default ON at revision 0, one `policy.changed` row per change, OFF keeps the static Test window) and `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`; item 4: `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)". | phase-4-self-tuning |
| `traffic.foreground_priority` | [§15.5, L2133](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Prioritize Foreground Work | **ON** | 인터랙티브 작업 우선 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `policy_foreground::seam_foreground_priority_defaults_on_and_changes_by_compare_and_set`; item 2: `policy_foreground::priority::foreground_priority_off_gives_the_foreground_job_its_fair_turn_and_on_restores_the_preference` and `policy_foreground::priority::an_unverified_signal_never_jumps_the_queue_with_the_switch_on_or_off`; item 3: `dashboard.test.ts` "Prioritize Foreground Work is a working switch: OFF and back ON are acknowledged, a refusal rolls back, and learning OFF shows its default-headroom line". | phase-4-learning-foreground |
| `traffic.start_rate_control` | [§15.5, L2134](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Smooth Job Bursts | **ON** | burst/rate 제한 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `traffic_policy::pol_004_every_policy_change_writes_before_and_after_audit` and `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`; item 2: `traffic_policy::audit_resource::policy_changed_commits_with_switch_and_survives_restart`; item 3: `policy_foreground::start_rate::start_rate_control_off_lifts_the_hold_and_on_restores_it_with_one_permit_and_one_start`; item 4: `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)". | phase-4-learning-foreground |
| `learning.enabled` | [§15.5, L2135](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Learn Local Workloads | **ON** | 온라인 비용 모델 갱신 | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#phase-4-self-tuning-and-polish) items 1-2: `learning::tests::learning_keys_default_on_and_round_trip_with_one_policy_changed_row_per_change`, `policy_learning::seam_learning_switch_round_trips_and_the_learning_read_answers` and `registered_commands::phase4_settings::phase4_settings_switch_round_trip_and_refusal_through_registered_commands`; item 3: POL-010 (`policy_learning::l1_cost_model_learning_off_and_the_safety_envelope`); item 4: `dashboard.test.ts` "Settings switch-only catalogue (AT-GUI-02)". | phase-4-self-tuning |
| `sweeper.enabled` | [§15.5, L2136](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Auto Sweep Development Junk | **ON** | 자동 GC Master | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-storage` `sweep_switch::tests::every_sweep_key_reads_its_srs_default_and_round_trips_on_the_switch_route` (SRS default, one `policy.changed` row per change); `arc-cli --test sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state` and `arc-cli --test sweep_caches` `swp_015_master_switches_block_every_delete_and_a_restart_resumes_an_interrupted_one` (OFF stops the Worktree and cache deletes, named `sweeper off`); `arc-cli --test sweep_headless` `coherence::a_closed_switch_skips_the_docker_preview_before_any_engine_call`. | phase-3-conversation-cache |
| `sweeper.processes` | [§15.5, L2137](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Kill Orphan Agent Processes | **ON** | 고아 프로세스 종료 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-storage` `sweep_switch::tests::every_sweep_key_reads_its_srs_default_and_round_trips_on_the_switch_route` (SRS default, one `policy.changed` row per change); `arc-cli --test sweep_processes` `seam_process_switch_round_trips_with_one_policy_changed_row_per_change` (default ON through built `arcctl`) and `scan_only_and_the_switch_off_record_candidates_and_signal_nothing` (OFF: recorded `sweeper.processes off`, nothing signalled). | phase-3-conversation-cache |
| `sweeper.browsers` | [§15.5, L2138](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Remove Orphan Agent Browsers | **ON** | 전용 브라우저·storage 삭제 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-storage` `sweep_switch::tests::every_sweep_key_reads_its_srs_default_and_round_trips_on_the_switch_route` (SRS default, one `policy.changed` row per change); `arc-cli --test sweep_browsers` `seam_browser_switch_round_trips_with_one_policy_changed_row_per_change` and `scan_only_and_switch_off_record_estimated_candidates_and_delete_nothing`. | phase-3-conversation-cache |
| `sweeper.conversations` | [§15.5, L2139](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Delete Old Agent Chat Histories | **ON** | inactive local conversation 삭제 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-cli --test sweep_conversations` `seam_conversation_switch_round_trips_with_one_policy_changed_row_per_change` (default ON, one `policy.changed` row per change) and `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record` (OFF: listed `sweeper.conversations off` and kept, not counted; back ON deleted once). | phase-3-conversation-cache |
| `sweeper.worktrees` | [§15.5, L2140](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Delete Abandoned Worktrees | **ON** | proven disposable dirty 포함 제거 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-storage` `sweep_switch::tests::every_sweep_key_reads_its_srs_default_and_round_trips_on_the_switch_route` (SRS default, one `policy.changed` row per change); `arc-cli --test sweep_worktrees` `seam_worktree_switch_round_trips_with_one_policy_changed_row_per_change` and `scan_only_and_switch_off_record_candidates_and_delete_nothing`. | phase-3-conversation-cache |
| `sweeper.cache` | [§15.5, L2141](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Clean Rebuildable Caches | **ON** | 재생성 가능한 cache 제거 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-cli --test sweep_caches` `seam_cache_switches_round_trip_with_one_policy_changed_row_per_change` (default ON) and `swp_015_r_012_cache_switch_off_keeps_and_shared_caches_need_their_own_switch` (OFF: every cache listed and kept; back ON the rebuildable cache is removed). | phase-3-conversation-cache |
| `sweeper.shared_cache` | [§15.5, L2142](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Clean Shared Dependency Caches | **OFF** | 공유 캐시의 검증된 범위만 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-cli --test sweep_caches` `seam_cache_switches_round_trip_with_one_policy_changed_row_per_change` (default OFF) and `swp_015_r_012_cache_switch_off_keeps_and_shared_caches_need_their_own_switch` (OFF: a shared dependency cache stays protected `sweeper.shared_cache off`; ON removes only the verified scope). | phase-3-conversation-cache |
| `sweeper.disk_pressure` | [§15.5, L2143](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Sweep More on Low Disk | **ON** | 디스크 압박 시 우선 회수 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-cli --test sweep_caches` `seam_cache_switches_round_trip_with_one_policy_changed_row_per_change` (default ON) and `pressure::swp_016_low_disk_starts_an_early_ranked_pass_and_with_the_switch_off_the_order_is_unchanged` (ON: low free space starts a ranked pass recorded `low disk`; OFF: no early pass and the order is unchanged). | phase-3-conversation-cache |
| `sweeper.scan_only` | [§15.5, L2144](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Scan Only (No Deletion) | **OFF** | ON이면 파괴적 실행 금지 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-conversation-and-cache) `arc-storage` `sweep_switch::tests::every_sweep_key_reads_its_srs_default_and_round_trips_on_the_switch_route` (SRS default, one `policy.changed` row per change); the SWP-017 tests (`sweep_worktrees`, `sweep_browsers`, `sweep_processes` `scan_only_and_*`), `arc-cli --test sweep_worktrees` `at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state`, `arc-cli --test sweep_conversations` `guards::at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record` and `arc-cli --test sweep_caches` `swp_015_master_switches_block_every_delete_and_a_restart_resumes_an_interrupted_one` (ON: record-only, nothing deleted). | phase-3-conversation-cache |
| `sweeper.project_roots` | [§15.5, L2145](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Sweep My Project Folders | **OFF** (루트 0개) | 사용자 등록 폴더 목록; 등록 시 ON, 모두 제거 시 OFF | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `seam_a`; `sweep_project` `registration::swp026_roots_are_registered_paused_and_removed_with_one_notice_and_an_audited_switch`. | phase-3-sweep-foundation |
| `sweeper.build_artifacts` | [§15.5, L2146](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Delete Stale Build Output (30 days) | **ON** | 등록 루트 내 gitignore된 알려진 빌드 산출물 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-2 pass: `sweep_project` `scan::swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name`. | phase-3-sweep-foundation |
| `sweeper.dependency_dirs` | [§15.5, L2147](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Delete Unused Dependencies (90 days) | **OFF** | 등록 루트 내 gitignore된 `node_modules`/`.venv`류 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-2 pass: `seam_a`; `sweep_project_more` `dependencies::at_swp_17_dependency_switch_off_then_on_and_the_monorepo_is_one_candidate`. | phase-3-sweep-foundation |
| `sweeper.docker` | [§15.5, L2148](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Sweep Unused Docker Resources | **ON** (호환 시) | 미사용 이미지·정지 컨테이너·익명 볼륨; 비호환이면 비활성 표시 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `sweep_docker` `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`, `compat::at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable`. | phase-3-sweep-foundation |
| `sweeper.docker_named_volumes` | [§15.5, L2149](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Also Delete Named Volumes | **OFF** | 이름 있는 볼륨 포함 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-2 pass: `sweep_docker` `volumes::at_swp_20_named_volume_waits_for_its_switch_and_switches_gate_every_delete`. | phase-3-sweep-foundation |
| `telemetry.enabled` | [§15.5, L2150](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Share Anonymous Usage Statistics | **ON** | 익명 집계 이벤트 외부 전송; OFF 시 즉시 중단 | Phase 3 | Complete | Complete | Complete: [closing list](closing.md#phase-3-project-docker-and-telemetry-sweep) Items 1-3 pass: `seam_c`; `sweep_telemetry` `acceptance::at_swp_21_off_discards_three_queued_events_and_nothing_is_sent_after`; `registered_commands` `sweep_telemetry::telemetry_status_registered_command_shows_three_queued_events_and_off_discards_them`; `sweep_telemetry_boundary` `boundary::the_queue_evicts_the_oldest_first_and_each_telemetry_change_is_one_audit_row`. | phase-3-sweep-foundation |
| `startup.daemon` | [§15.5, L2151](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Start Governor at Login | **ON** | 사용자 서비스 시작 | Phase 0 | Blocked | Blocked | Blocked: [closing list](closing.md#outcomes-wave-3-integration) item 1: `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`, `dashboard.test.ts` "switch catalogue keys" (acknowledge-then-commit, rollback with cause, no numeric input, locked policies stay text in both states); items 2-5 and S4: `arc-cli --test setup_lifecycle` `login_items::startup::startup_switches_drive_launchctl_disable_enable_and_refusals_roll_back` (the configured launchctl stub records `disable`/`enable gui/<uid>/dev.arc.daemon`; a refusal leaves value and revision unchanged; `setup status` reports the login item) and `login_items::switch_catalogue_seam_lane_b_login_items_keys_and_measurement_before_install`; launchctl(1) `enable | disable service-target` ("persists across boots"; `man 1 launchctl`, https://keith.github.io/xcode-man-pages/launchctl.1.html), cited in `crates/arc-platform/src/launchctl.rs`. Remaining: 6 (EXTERNAL: a real login or launchd bootstrap of the account; Windows and Linux). | switch-catalogue |
| `startup.desktop` | [§15.5, L2152](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Show ARC in Menu Bar / Tray | **ON** | UI 자동 시작 | Phase 0 | Blocked | Blocked | Blocked: [closing list](closing.md#outcomes-wave-3-integration) item 1: `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`, `dashboard.test.ts` "switch catalogue keys" (acknowledge-then-commit, rollback with cause, no numeric input, locked policies stay text in both states); items 2-5 and S4: `arc-cli --test setup_lifecycle` `login_items::startup::startup_switches_drive_launchctl_disable_enable_and_refusals_roll_back` (`setup install --desktop-app` writes `dev.arc.desktop.plist`, uninstall removes it, `disable`/`enable gui/<uid>/dev.arc.desktop` through the stub, refusal rollback, `setup status`); launchctl(1) `enable | disable service-target` ("persists across boots"; `man 1 launchctl`, https://keith.github.io/xcode-man-pages/launchctl.1.html), cited in `crates/arc-platform/src/launchctl.rs`. Remaining: 6 (EXTERNAL: a real login starting the app; a signed app bundle or SMAppService registration; Windows and Linux). | switch-catalogue |
| `notifications.cleanup` | [§15.5, L2153](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Cleanup Summary Notifications | **ON** | 디스크 회수 요약 | Phase 3 | Blocked | Blocked | Blocked: [closing list](closing.md#outcomes-wave-3-integration) item 1: `learning::catalogue_tests::catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed`, `dashboard.test.ts` "switch catalogue keys" (acknowledge-then-commit, rollback with cause, no numeric input, locked policies stay text in both states); items 2-4 and S4: `arc-daemon --test sweep_global_off` `cleanup_master::master_kinds::l624_master_off_holds_every_remaining_kind_and_cleanup_summaries_follow_their_switch` and `cleanup_master::switch_catalogue_seam_lane_c_cleanup_summary_read_follows_its_own_switch`, `arc-storage` `cleanup_summary::tests::*`, `registered_commands` `switch_catalogue::switch_catalogue_keys_and_reads_are_registered_and_typed` (a stored summary through the bridge) and `dashboard.test.ts` "Cleanup summary view (notifications.cleanup)". Remaining: 5 (EXTERNAL: OS notification-centre delivery). | switch-catalogue |
| `notifications.critical_pressure` | [§15.5, L2154](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Resource Pressure Alerts | **ON** | 위험 상황 알림 | Phase 4 | Blocked | Blocked | Blocked: [closing list](closing.md#other-phase-4-rows) item 1: `pressure_alerts::seam_the_switch_defaults_on_and_the_alert_read_answers`, `arc-storage` `pressure_alerts::tests::critical_pressure_switch_defaults_on_and_is_a_compare_and_set_with_one_row_per_change` and `dashboard.test.ts` "Resource Pressure Alerts switch"; item 2: `pressure_alerts::critical_pressure_on_records_one_deduplicated_alert_and_clears_it`, `pressure_alerts::critical_pressure_off_records_no_alert_and_on_again_records_the_next`, `phase4_pressure_alerts::phase4_pressure_alert_is_served_through_the_registered_bridge_command` and `meter.test.ts` "Resource pressure alert view". Remaining: 3 (EXTERNAL: an OS-raised Critical event delivered as a system notification). | phase-4-traffic-polish |
| `diagnostics.local` | [§15.5, L2155](ARC_SRS_2026-11-06.md#155-전역-스위치-카탈로그-및-초기값) | Keep Local Diagnostics | **ON** | redacted local audit | Phase 4 | Complete | Complete | Complete: [closing list](closing.md#other-phase-4-rows) item 1: `diagnostics_local::seam_the_switch_defaults_on_and_each_change_writes_one_policy_changed_row`, `diagnostics_local::diagnostics_local_refuses_a_stale_revision_and_writes_no_policy_changed_row` and `dashboard.test.ts` "Keep Local Diagnostics switch"; item 2: `diagnostics_local::diagnostics_local_keeps_one_redacted_entry_while_on_and_none_after_off`, `diagnostics_local::diagnostics_local_log_is_bounded_by_rotation` and the `arc-daemon` `entry::diagnostics_log::…` redaction tests. | phase-4-closeout |

## Focused Governor acceptance evidence

All 15 frozen native case groups have affirmative task-8 execution evidence. Their selectors are mapped in `nativeAcceptance.testSelectors`; the exact argv, exits, counts and raw-log hashes are in `task8.checks`. Case groups overlap tests and observations, so **15 groups does not mean 15 unique tests**. Receipt command counts below are unique only within their command; overlapping focused commands are not summed into a new total.

| Governor case | Obligation | Phase | Status | Selectors | Evidence | Observation boundary | Cycle |
| --- | --- | --- | --- | --- | --- | --- | --- |
| GV-N01 | Owner/default/commit/durability | Phase 1 | Complete | T01, T02, T03 | [GV-N01](.arc-verify/governor/integration.json#/nativeAcceptance/cases/0) | Owner socket and writer boundary; ON/0, COMMIT before ACK, restart receipt. | governor-2026-11-13 |
| GV-N02 | One-slot A/B pause | Phase 1 | Complete | T04 | [GV-N02](.arc-verify/governor/integration.json#/nativeAcceptance/cases/1) | A runs; B queues at zero starts, then starts once unreserved; A survives. | governor-2026-11-13 |
| GV-N03 | Further paused bypass | Phase 1 | Complete | T04, T05 | [GV-N03](.arc-verify/governor/integration.json#/nativeAcceptance/cases/2) | Supported paused C/D launch once with no permit despite injected fresh Critical. | governor-2026-11-13 |
| GV-N04 | Permit accounting | Phase 1 | Complete | T04, T06 | [GV-N04](.arc-verify/governor/integration.json#/nativeAcceptance/cases/3) | Scheduled permits release; paused children add none; nested roots retain ownership. | governor-2026-11-13 |
| GV-N05 | Durable OFF restart | Phase 1 | Complete | T04, T01 | [GV-N05](.arc-verify/governor/integration.json#/nativeAcceptance/cases/4) | Same SQLite DB and revision survive isolated-daemon restart; no automatic replay. | governor-2026-11-13 |
| GV-N06 | Resume admission | Phase 1 | Complete | T04, T07 | [GV-N06](.arc-verify/governor/integration.json#/nativeAcceptance/cases/5) | Fresh Critical holds E; Normal recovers; F queues on the restored one-slot window. | governor-2026-11-13 |
| GV-N07 | Duplicate/conflict/no-op | Phase 1 | Complete | T08, T09, T10 | [GV-N07](.arc-verify/governor/integration.json#/nativeAcceptance/cases/6) | CAS, identity conflict, replay, no-op, maximum revision and receipt capacity/eviction. | governor-2026-11-13 |
| GV-N08 | Writer backlog | Phase 1 | Complete | T11, T07, T12 | [GV-N08](.arc-verify/governor/integration.json#/nativeAcceptance/cases/7) | Real SQLite backlog and synchronized writer tickets; no stale pre-lock decision. | governor-2026-11-13 |
| GV-N09 | Reserved-before-launch race | Phase 1 | Complete | T13, T14 | [GV-N09](.arc-verify/governor/integration.json#/nativeAcceptance/cases/8) | Retire known-unspawned reservation; count actual target starts and releases. | governor-2026-11-13 |
| GV-N10 | Grant/release serialization | Phase 1 | Complete | T15, T14, T16, T17 | [GV-N10](.arc-verify/governor/integration.json#/nativeAcceptance/cases/9) | Pause/resume vs Ready/expiry/UNSPAWNED; healthy and fallback sampler paths. | governor-2026-11-13 |
| GV-N11 | Cancellation | Phase 1 | Complete | T18, T19, T20, T21 | [GV-N11](.arc-verify/governor/integration.json#/nativeAcceptance/cases/10) | Queued/converted/terminal cancellation and late UNSPAWNED do not revive work. | governor-2026-11-13 |
| GV-N12 | Lost acknowledgments | Phase 1 | Complete | T22, T23, T24, T25 | [GV-N12](.arc-verify/governor/integration.json#/nativeAcceptance/cases/11) | Lost mutation/native reply; current state plus original receipt; no blind respawn. | governor-2026-11-13 |
| GV-N13 | Reconnect and client convergence | Phase 1 | Complete | T08, T26, T27, T28 | [GV-N13](.arc-verify/governor/integration.json#/nativeAcceptance/cases/12) | Cross-client/current-revision reconciliation, stale replies and persistent intent. | governor-2026-11-13 |
| GV-N14 | Compatibility | Phase 1 | Complete | T29, T30, T31, T32, T33 | [GV-N14](.arc-verify/governor/integration.json#/nativeAcceptance/cases/13) | Protocol 1, strict legacy shapes, fail-open, Meter, command semantics and migration bytes. | governor-2026-11-13 |
| GV-N15 | Rust-derived contract and interaction | Phase 1 | Complete | T34, T35, T36 | [GV-N15](.arc-verify/governor/integration.json#/nativeAcceptance/cases/14) | Rust-derived TS byte/fixture/compiler/decoder agreement and keyboard DOM interactions. | governor-2026-11-13 |

The synchronized primary sequence records child-count vector **[1, 1, 1, 1, 1, 1]**. B has zero starts while queued. A's original permit is unchanged by pause; B/C/D have UNRESERVED mode and no permit generation. Scheduled A/E/F end with three RELEASED permits and **zero active permits**. Each actual target exits 17; SQLite outcome, CLI failed/exit status, registered bridge and stored Meter reports agree. Root Meter reports explicitly retain `unobserved_descendants` and do not claim complete descendant accounting. A/B/C finish before the controlled persistence restart; this sequence alone is not the complete live-scheduled-job crash/reconnect test.

The switch trace is **ON/0 → OFF/1 → restart OFF/1 → ON/2**, with SQLite enabled/revision/update timestamp matching CLI and the registered bridge. The recovery cases separately preserve historical committed receipts even when current switch revision is newer. A lost response or absent receipt never proves rollback. The actual SystemSource smoke is separate from injected Critical pressure; its CPU/RSS samples are not a representative idle benchmark.

### Deterministic desktop G01–G13

All thirteen experience cases are represented by the executed Governor DOM/contract suite. These are deterministic React/Base UI and DTO fixtures; production daemon execution is established by the native cases above. No browser E2E, rendered contrast or human VoiceOver check is claimed.

| Experience case | Expected behavior | Phase | Status | Evidence | Cycle |
| --- | --- | --- | --- | --- | --- |
| G01 | Initial loading; saved OFF is authoritative | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G02 | Fresh ON/OFF renders Active/Paused from Governor evidence | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G03 | Applying state; one immutable mutation; focus retained | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G04 | Only committed ACK confirms requested state | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G05 | Confirmed rejection restores prior confirmed state | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G06 | Lost ACK/timeout/disconnect stays uncertain | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G07 | Identity-aware readback; no receipt at base cannot settle | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G08 | Cross-client conflict without automatic rebase | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G09 | Older revisions cannot regress; equal-conflicting replies become unavailable | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G10 | Unavailable is distinct from OFF/daemon health/refresh state | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G11 | Pending mutation survives About/hide/reopen | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G12 | Reconnect reads current state and original receipt | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |
| G13 | Backlog/cancelled waiter does not invent rollback | Phase 1 | Complete | [18 Governor DOM/contract checks](.arc-verify/governor/integration.json#/task8/checks/desktop-interactions) | governor-2026-11-13 |

## Focused Python TEST acceptance evidence

The [immutable Python contract](../../.arc-verify/python-tests/contract.md) bounds this slice at accepted HEAD `6b94c0bd3b309ae7b5d7ce4c3ebef50b62b5e85c`. The [documented grammar](../managed-exec.md#python-test-commands) agrees with the [entrypoint/core-selector fixtures](../../crates/arc-detector/tests/python_tests.rs#python_entrypoints_and_core_selectors_are_test), [unresolved/budget fixtures](../../crates/arc-detector/tests/python_tests.rs#unresolved_python_forms_observe_within_budget) and [no-execution/no-import fixtures](../../crates/arc-detector/tests/python_tests.rs#python_classification_never_executes_or_imports). These map DET-003/004/008 without broadening literal-text classification or executing tools during classification. Matching-interpreter probes occur only in the offline execution-fixture setup.

The native and registered targets import the same maintained scenario module; the registered target supplies the production Tauri command handler through its MockRuntime shell, without GUI/browser interaction. The four TEST pairs map DET-003/004, TRF-001/002 and the supported subset of AT-TRF-01; semantics map TRF-005 and AT-TRF-07. These are supplemental evidence references, not new requirement/AT IDs or additions to the primary inventory.

| Python scenario | Native daemon entry | Registered desktop entry |
| --- | --- | --- |
| Python then Cargo TEST | [python_then_cargo_one_test_slot](../../crates/arc-daemon/tests/traffic_python_tests.rs#python_then_cargo_one_test_slot) | [python_then_cargo_one_test_slot](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#python_then_cargo_one_test_slot) |
| Cargo TEST then Python | [cargo_then_python_one_test_slot](../../crates/arc-daemon/tests/traffic_python_tests.rs#cargo_then_python_one_test_slot) | [cargo_then_python_one_test_slot](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#cargo_then_python_one_test_slot) |
| Python then Bun TEST | [python_then_bun_one_test_slot](../../crates/arc-daemon/tests/traffic_python_tests.rs#python_then_bun_one_test_slot) | [python_then_bun_one_test_slot](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#python_then_bun_one_test_slot) |
| Bun TEST then Python | [bun_then_python_one_test_slot](../../crates/arc-daemon/tests/traffic_python_tests.rs#bun_then_python_one_test_slot) | [bun_then_python_one_test_slot](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#bun_then_python_one_test_slot) |
| Original execution semantics | [native_python_execution_semantics](../../crates/arc-daemon/tests/traffic_python_tests.rs#native_python_execution_semantics) | [registered_python_execution_semantics](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#registered_python_execution_semantics) |
| Lifecycle and compatibility | [native_python_lifecycle_and_compatibility](../../crates/arc-daemon/tests/traffic_python_tests.rs#native_python_lifecycle_and_compatibility) | [registered_python_lifecycle_and_compatibility](../../apps/desktop/src-tauri/tests/traffic_python_tests.rs#registered_python_lifecycle_and_compatibility) |

The [shared contention assertions](../../crates/arc-daemon/tests/traffic_python_tests/contention.rs) synchronize actual test-body entry and explicit release for real pytest, `cargo test --offline -- --nocapture` and `bun test` in distinct offline project roots. Every second command has zero executable/body starts before release; the persisted TEST-permit interval sweep has high-water one; both commands execute exactly once and both permits release. SQLite, actual CLI and registered diagnostic/Meter reads reconcile the same IDs, classifications, outcomes and permit generations/states. A separate BUILD/Python TEST case proves the existing global CPU budget; it is not substituted for any required TEST-window pair.

The [retained Python gates](../../.arc-verify/python-tests/gates.json) record 7/7 passing tests, including matching Python/pytest readiness. The [retained Python QA](../../.arc-verify/python-tests/qa.json) separately record 7/7 Python tests and 29/29 registered-command tests; their [shared mixed-pair scenarios](../../crates/arc-daemon/tests/traffic_python_tests/contention.rs) retain the job/permit facts. Shared scenarios and overlapping commands are not summed as unique product acceptance. These are delivered focused execution receipts, not final-input gate/coverage/QA verdicts.

Real console/module/unittest discovery and selector cases compare direct/wrapped success, failure, exits 0/1/17, exact stdout/stderr/stdin, cwd/environment, original executable/argv/import behavior and real venv paths. Lifecycle receipts additionally cover Governor pause/resume, fresh injected Critical pressure, queued cancellation with zero starts, native/forwarded signals, nested permit/Meter lineage, lost acknowledgments and owned daemon restart. AT-TRF-05/06/09/10 received that narrower evidence and stayed Partial in that cycle; AT-TRF-05 and AT-TRF-06 were later completed against their own lists in the [Phase 1 entry cycle](#phase-1-entry-integration-evidence). Negotiated protocol-1 diagnostics expose Python facts; legacy projections stay unresolved without changing SQLite facts. Synthetic unsupported/hung/absent peers establish separate compatibility/outage observations with one original execution; they are not described as production-daemon faults or as new deadline proofs. No responsiveness, adoption or profitability result follows from these fixtures.

## Focused native tool-family evidence

The immutable [amendment-18 contract](../../.arc-verify/native-tool-families/contract.md) freezes seven command/class combinations and both arrival orders for each against an existing same-class Cargo peer (14 descriptors). The [Go](../../crates/arc-detector/tests/native_go.rs), [SwiftPM](../../crates/arc-detector/tests/native_swift.rs) and [CMake/CTest](../../crates/arc-detector/tests/native_cmake.rs) grammar fixtures include positive/negative, checked-budget and poisoned-executable/project cases. Classification never evaluates project code. These references add evidence mappings, not primary SRS IDs.

Task-5 repairs the supported-runner workspace failures without altering the native grammar or admission interface. The [controlled-clock admission regression](../../crates/arc-cli/src/exec/governor/admission/tests.rs) checks that busy retries retain their original deadline, a healthy queued reply renews it, and the same possibly committed identity remains uncertain at expiry. The real authenticated-socket fixture now accepts complete frames on macOS and tolerates an already-disconnected peer. The [SQLite-busy contention fixture](../../crates/arc-daemon/tests/traffic_cli/robustness.rs) pauses after the real queue acknowledgment, verifies the locked writer returns DB_BUSY, observes two queued CLI poll sockets, and releases the lock without a timed sleep. Signal delivery to the held lifecycle fixture is published atomically. Focused checks and failures are recorded in native gates. The exact full workspace run, including Swift-backed cases, desktop build/smoke, final-input coverage and unchanged harness passed in the supported runner on input `6d6e57e7ce3fc8259c33470c4c96135ffcc39879198974d23c35f1b2bfd9298c`; the next evidence-only check remains required.

The Swift cleanup fixture now publishes its branch and intended `cat` PIDs atomically, verifies both parent-child identities, and waits for the FIFO reader and its blocked thread before testing cleanup. This avoids mistaking the short-lived marker-publishing process for the intended descendant. For intended Swift BUILD failures, the plugin generates the compiler-error source only after its native build-tool barrier is released; held and completed cases assert the generated source's absence and contents respectively. The real SwiftPM [stream checks](../../crates/arc-daemon/tests/traffic_native_tools/swift/streams.rs) require UTF-8, the controlled payload, ordered frames, their expected channel and matching frame bytes; independently varying vendor progress is not compared. The [synthetic forwarding fixture](../../crates/arc-daemon/tests/traffic_native_tools/swift/forwarding.rs) separately verifies exact bytes and order on both channels through production admission, including loss, reordering and corruption of progress-shaped lines; it is not a real SwiftPM execution. The CLI's controlled-clock recent-job traversal tests all 50 supplied outcomes and expiration of the shared deadline; the restored baseline real-daemon test requires the expected persisted outcome for each of all 50 rows. The [full CLI busy regression](../../crates/arc-cli/src/exec/transport/preparation_tests/native_tools/busy/deadline.rs) uses a virtual clock and a scripted peer returning Busy through expiry, checks no early child and one eventual execution, and retains the identity and witness. The repaired real SwiftPM comparisons passed in the supported runner. The independent QA artifact records its refreshed review and F13; the operator deferred F13 to the next reliability cycle.

The supported runner's exact `cargo test --workspace` passed at 15:05–15:25 UTC on input `162a656aebba25b2bb32f81e73bf94f0ac0ce88128b82771254876fa659fcb2b`, including the corrected real SwiftPM tests. Its following Bun gate failed because the coverage inventory stopped a test-only `let` at the struct literal's closing brace. The [existing inventory parser](../../scripts/coverage/source.ts) now consumes such statements through their semicolon; [regressions](../../scripts/coverage/accounting.test.ts) preserve production lines, omit the test-only timing lines and reject shared-line ambiguity. Focused accounting passed 29 tests. This parser and test repair changed the measured input, so that workspace pass, the failed Bun receipt and the older coverage collection are historical. The subsequent supported run passed on input `6d6e57e7ce3fc8259c33470c4c96135ffcc39879198974d23c35f1b2bfd9298c`.

### Remaining test reliability risks

The mission-owned `native_recovery::owned_tree_tests::owned_tree_unwind_during_initial_capture_still_cleans_the_descendant` in `crates/arc-cli/tests/governor/native_recovery/owned_tree_tests.rs:329-347` failed with `cannot freeze fixture process` from `crates/arc-cli/tests/governor/native_recovery/owned_tree_cleanup.rs:186-215` in the coverage run `target/av-runner/coverage/runs/2026-11-15T17-36-25-687Z-c3098fad-26c9-4d1e-8d61-b0519debd232/06-command.json`. The retry `target/av-runner/coverage/runs/2026-11-15T17-38-37-418Z-dd0efdbc-4454-4020-9405-8bfd9670ecfe/06-command.json` passed the test and collection on the same input `a9a120d56d0cc02e143b500a8b6b1dff0c6bed6f5cf7df0ff76b0219558d2b6a`. QA finding F13 documents the intermittent fixture failure; its underlying cause remains unconfirmed. The operator's 19:35 UTC ruling defers repair to the next reliability cycle and does not treat this recorded item as a blocker for this mission.

The unchanged baseline `exec::descriptors::tests::child_hook_restores_sigpipe_after_command_setup` at `crates/arc-cli/src/exec/descriptors.rs:90` passed in the instrumented run starting 15:59:21 UTC and failed when its child ended by signal in the run starting 16:19:32 UTC, both on input `ccd015e86c345911de0137722f23065f814111243cea8fb7dd0ed99643ee2dd6`. Both coverage runs failed overall; the earlier failure was the Swift cleanup fixture, not this test. The respective command records and full output are in `target/av-runner/coverage/runs/2026-11-15T15-59-20-291Z-748a4fc2-97bb-4bf7-986e-a8a17eb06770/06-command.json` and `target/av-runner/coverage/runs/2026-11-15T16-19-30-713Z-3cbe5c28-34dc-4f3a-b4dd-19a6ad3e1815/06-command.json`. Under the operator's class-2 ruling, this unchanged test remains for the next reliability cycle. The later supported run collected current-input coverage and passed the unchanged harness using its reuse receipt.

The pre-existing `db_worker::traffic::witness_repair_tests::owner_killed_after_grant_before_spawn_releases_from_initial_witness` in `crates/arc-daemon/src/db_worker/traffic_witness_repair_tests.rs:189` is unchanged from the accepted baseline. On input `296885f8d1805809b24209ba5b662f2d5a8b0e28f4083f8d2d11e8338930bdf4`, the exact workspace run starting 14:32:23 UTC failed on an absent legacy witness; the diagnostic run starting 14:33:41 UTC passed that test on the same input. Receipts: `target/av-runner/gates/cargo-test-workspace.failed-2026-11-15T14-32-23-967Z.json` and `target/av-runner/gates/cargo-test-workspace-all.json`; the latter used `--no-fail-fast`. This intermittent baseline test remains for the operator's next reliability cycle.

The restored baseline `terminal_outcomes::recent_fifty_lifecycle_exits_are_resolved_with_the_shared_deadline` in `crates/arc-daemon/tests/traffic_cli/terminal_outcomes.rs:38` passed during the exact run starting 13:40:33 UTC and failed with `outcome unknown` during the diagnostic run starting 13:58:37 UTC on identical input `a1d9fdf983f0a606ae4f1f201068acf32b7fa93e7cb42403492f93c1acfe3846`. Receipts: `target/av-runner/gates/cargo-test-workspace.failed-2026-11-15T13-40-33-593Z.json` and `target/av-runner/gates/cargo-test-workspace-all.failed-2026-11-15T13-58-37-554Z.json`. Both workspace runs failed elsewhere or overall; the later passing diagnostic used a weakened test and is not evidence that the original passed. The operator's disk cleanup overlapped the failure; its cause is unconfirmed. The restored test subsequently passed in the exact workspace run starting 18:19:30 UTC on input `6d6e57e7ce3fc8259c33470c4c96135ffcc39879198974d23c35f1b2bfd9298c`.

Both [daemon acceptance](../../crates/arc-daemon/tests/traffic_native_tools.rs) and [registered desktop acceptance](../../apps/desktop/src-tauri/tests/traffic_native_tools.rs) import the same real-tool scenarios. Offline fixtures prepare private writable caches/build trees and native barriers, and are designed to compare original command semantics and reconcile job IDs, class/reason, outcome, reservation and Meter facts through SQLite, CLI and the selected registered reader. The supported runner passed real SwiftPM frame checks and the exact workspace gate on input `6d6e57e7ce3fc8259c33470c4c96135ffcc39879198974d23c35f1b2bfd9298c`; pair IDs, job/permit facts, output hashes and failures retain their recorded scope in [gates.json](../../.arc-verify/native-tool-families/gates.json). The Actor sandbox cannot run SwiftPM. The next supported evidence-only check and final review remain outstanding.

The existing BUILD, TEST and LINT classes cover respectively Go build/Swift build/CMake build, Go test/Swift test/CTest, and Go vet. Their default windows are one each; the shared default budget is 2000 CPU millicores and 4 GiB, with the daemon-start CPU override described in [managed execution](../managed-exec.md#shared-admission). Supported native commands inherit `ARC_TRAFFIC_LINEAGE` without injection. Current nested clients use live-ancestor sidecars, and the daemon verifies ancestry before reusing a permit; the environment value by itself is not authorization. The focused [Go regression](../../crates/arc-cli/tests/governor/native_recovery/native_environment.rs) compares absent, empty and caller-supplied values against direct execution and covers scheduled, nested and protocol-1 fallback routes. It checks that a nested client prefers the live sidecar over a changed environment value and that an unrelated process presenting a copied claim waits for the held slot. A [synthetic executable route matrix](../../crates/arc-cli/tests/governor/native_recovery/native_routes.rs) checks all seven classifications and the three lineage states through production admission without running SwiftPM. Real Swift-backed execution passed in the supported runner on the input recorded above.

Task-7 environment repair, Actor snapshot `64121e9476741a4612284e75d3d6d02a02cbd30e` (tree `c4f778c7a26785a9052cd72606c19285791a447d`), adds identity-bound fixture registrations and retains the unreaped session leader until owned children are enumerated. Its PID/session reuse, early-unwind and orphan checks are fixture-safety evidence, not final-gate or stream acceptance. The Actor's focused checks from the repository root passed:

- `cargo test --offline -p arc-daemon --test traffic_native_tools shared_registration_is_exact_and_family_signatures_compile` — 1 passed; prepares the local daemon fixture without Swift execution.
- `cargo test --offline -p arc-cli --bin arcctl native_environment -- --nocapture` — 2 passed.
- `cargo test --offline -p arc-cli --test governor owned_tree -- --nocapture` — 11 passed, including deliberately caught unwind and injected-error cases.
- `cargo test --offline -p arc-cli --test governor native_recovery::native_routes::native_environment_each_route_preserves_all_lineage_states_through_production_admission -- --exact --nocapture` — 1 passed.
- `cargo test --offline -p arc-cli --test governor native_recovery::native_environment::native_environment_real_go_preserves_lineage_and_nested_permit_and_legacy_fallback -- --exact --nocapture` — 1 passed.

For these focused results, SHA-256 `bde1f993b6e927cc0d93fb308c28fa9706c04c881db721041c59055f72d7748b` covers sorted relative path, NUL, file bytes, NUL for `crates/arc-cli/src/exec.rs`, `crates/arc-cli/src/exec/native_environment.rs`, `crates/arc-cli/tests/governor/native_recovery.rs`, and the seven files under `crates/arc-cli/tests/governor/native_recovery/` named `native_environment.rs`, `native_routes.rs`, `owned_tree.rs`, `owned_tree_cleanup.rs`, `owned_tree_monitor.rs`, `owned_tree_tests.rs` and `owned_tree_registration_tests.rs`. This is a scoped file digest, not a full workspace or gate input identity. The initial cleanup run had four failures because the retained zombie was treated as stoppable; the subsequent code repair and focused rerun passed. A mistaken `cargo test --offline -p arc-cli --lib native_environment -- --nocapture` invocation failed because the package has no library target; the corrected binary-target command is listed above.

Task-7 review repair uses Actor snapshot `6db935755cc6bab61912c941c2760835c2c50d00` (tree `762bcd8173ada2dee980c849cbfcd4a37ee56216`); the repair is an uncommitted Actor-worktree change, not part of the accepted baseline `6918f14acd866efd5acd8a0ae3225aad36eeb29c`. HEAD and its tree were verified locally; the supplied snapshot and worker refs were not present in this Actor checkout. The Actor used `oma-backend`; Serena was unavailable, so code inspection used scoped reads of identified files and Git inventory. Fixture cleanup now checks both live identity and the stopped process's start token, discards child lists if their parent changes, and uses macOS audit-token PID generations for stop and termination. A kernel unique ID prevents a replacement from being selected after an exec or PID reuse. Deterministic tests cover mismatch, indeterminate identity, changed stopped-state identity and replacement during signaling/enumeration; a real child confirms that the kernel rejects a stale generation. These are fixture-safety checks, not final stream or gate evidence.

On this Actor's macOS 27.2.1 environment, the following focused, non-Swift checks passed from the repository root:

- `cargo test --offline -p arc-daemon --test traffic_native_tools shared_registration_is_exact_and_family_signatures_compile` — 1 passed; prepared the daemon fixture.
- `cargo test --offline -p arc-cli --bin arcctl native_environment -- --nocapture` — 2 passed.
- `cargo test --offline -p arc-cli --test governor owned_tree -- --nocapture` — 17 passed, including deliberately caught unwind and injected-error cases.
- `cargo test --offline -p arc-cli --test governor native_recovery::native_routes::native_environment_each_route_preserves_all_lineage_states_through_production_admission -- --exact --nocapture` — 1 passed.
- `cargo test --offline -p arc-cli --test governor native_recovery::native_environment::native_environment_real_go_preserves_lineage_and_nested_permit_and_legacy_fallback -- --exact --nocapture` — 1 passed.
- `cargo clippy --offline -p arc-cli --test governor -- -D warnings` — passed.

The relevant scoped source SHA-256 is `ddaae5b35e424768d46a7f2034802524ff576911d0dc97f73469579476be845b`, calculated as sorted relative path, NUL, file bytes, NUL for `crates/arc-cli/src/exec.rs`, `crates/arc-cli/src/exec/native_environment.rs`, `crates/arc-cli/tests/governor.rs`, `crates/arc-cli/tests/governor/native_recovery.rs`, and `native_environment.rs`, `native_routes.rs`, `owned_tree.rs`, `owned_tree_cleanup.rs`, `owned_tree_cleanup_tests.rs`, `owned_tree_monitor.rs`, `owned_tree_process.rs`, `owned_tree_registration_tests.rs` and `owned_tree_tests.rs` under `crates/arc-cli/tests/governor/native_recovery/`. It is not a full workspace or gate input identity. The first cleanup run failed one of 16 tests when an already-exited process was reported as an unresolved signal error; the revised cleanup reports such errors only while the identity remains present, and the final 17-test run passed. An initial unqualified `--exact` filter selected zero tests and is not counted as evidence. Final-input gates and Swift-backed execution remain with the supported runner.

Shared Python/Governor deterministic cases remain the single recovery implementation for pause/resume, fresh injected Critical pressure, queued cancellation, canonical-root nesting, restart, uncertain acknowledgments and bounded outage fail-open. Injected faults remain separate from production contention. [Desktop contract and DOM tests](../../apps/desktop/tests/traffic-scripts.test.ts) extend the existing journey to all seven forms; cold and retained legacy reads without admission show “Scheduling details unavailable; reservations unconfirmed” and retain historical facts without asserting release.

The preceding native-tool-family cycle updated DET-003/004/008 and TRF-001/002/005 evidence/cycle text only. Primary phases, declarations, statuses, reciprocal mappings and all 18 phase summaries are unchanged: Requirements 165 (13 Complete, 42 Partial, 110 Pending), Acceptance 47 (1 Complete, 14 Partial, 32 Pending), Catalogs 104 (9 Complete, 38 Partial, 57 Pending), overall 316 (23 Complete, 94 Partial, 199 Pending, zero Blocked). The Pending split remains 24 Unverified and 175 Outstanding. Seven declared forms and 28 required entrypoint/pair cases add zero primary completions. DET-003 and TRF-001 remain Partial; broader DET-003, vendor integration and native Windows acceptance remain open.

In that preceding native-tool-family cycle, integration and independent lane QA depended on the three delivered lanes and ran alongside one another. QA alone wrote qa.json; changed reviewed inputs receive focused hash review. The six final gates, affected desktop checks, final-input coverage and unchanged-harness reuse remain distinct from focused native fixtures. Consult actual outcomes in gates instead of inferring success from source registration.

## Completion counts by primary phase

These are row-level accounting totals. **No phase is declared finished**: the SRS DoDs include broader OS/vendor/GC/user-workload obligations beyond complete individual rows. Every row is counted once in its own inventory. A cross-reference, supplemental toggle, Governor case or experience case never increases one of the three primary inventory totals.

### Validator status counts

| Inventory | Phase | Total | Complete | Partial | Pending | Blocked |
| --- | --- | --- | --- | --- | --- | --- |
| Requirements | Phase 0 | 19 | 12 | 0 | 0 | 7 |
| Requirements | Phase 1 | 34 | 32 | 0 | 0 | 2 |
| Requirements | Phase 2 | 24 | 17 | 0 | 0 | 7 |
| Requirements | Phase 3 | 55 | 27 | 0 | 0 | 28 |
| Requirements | Phase 4 | 29 | 21 | 0 | 0 | 8 |
| Requirements | Phase 5 | 4 | 0 | 0 | 0 | 4 |
| Acceptance | Phase 0 | 4 | 2 | 0 | 0 | 2 |
| Acceptance | Phase 1 | 10 | 10 | 0 | 0 | 0 |
| Acceptance | Phase 2 | 7 | 6 | 0 | 0 | 1 |
| Acceptance | Phase 3 | 22 | 15 | 0 | 0 | 7 |
| Acceptance | Phase 4 | 4 | 2 | 0 | 0 | 2 |
| Acceptance | Phase 5 | 0 | 0 | 0 | 0 | 0 |
| Catalogs | Phase 0 | 17 | 8 | 0 | 0 | 9 |
| Catalogs | Phase 1 | 27 | 25 | 0 | 0 | 2 |
| Catalogs | Phase 2 | 12 | 9 | 0 | 0 | 3 |
| Catalogs | Phase 3 | 31 | 24 | 0 | 0 | 7 |
| Catalogs | Phase 4 | 11 | 8 | 0 | 0 | 3 |
| Catalogs | Phase 5 | 6 | 0 | 0 | 0 | 6 |

### Unverified versus outstanding scope

Pending is split below without changing validator vocabulary. For each row, Total = Complete + Partial + Unverified + Outstanding + Blocked, and Pending = Unverified + Outstanding.

| Scope inventory | Primary phase | Total | Complete | Partial | Unverified | Outstanding | Blocked |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Requirements | Phase 0 | 19 | 12 | 0 | 0 | 0 | 7 |
| Requirements | Phase 1 | 34 | 32 | 0 | 0 | 0 | 2 |
| Requirements | Phase 2 | 24 | 17 | 0 | 0 | 0 | 7 |
| Requirements | Phase 3 | 55 | 27 | 0 | 0 | 0 | 28 |
| Requirements | Phase 4 | 29 | 21 | 0 | 0 | 0 | 8 |
| Requirements | Phase 5 | 4 | 0 | 0 | 0 | 0 | 4 |
| Acceptance | Phase 0 | 4 | 2 | 0 | 0 | 0 | 2 |
| Acceptance | Phase 1 | 10 | 10 | 0 | 0 | 0 | 0 |
| Acceptance | Phase 2 | 7 | 6 | 0 | 0 | 0 | 1 |
| Acceptance | Phase 3 | 22 | 15 | 0 | 0 | 0 | 7 |
| Acceptance | Phase 4 | 4 | 2 | 0 | 0 | 0 | 2 |
| Acceptance | Phase 5 | 0 | 0 | 0 | 0 | 0 | 0 |
| Catalogs | Phase 0 | 17 | 8 | 0 | 0 | 0 | 9 |
| Catalogs | Phase 1 | 27 | 25 | 0 | 0 | 0 | 2 |
| Catalogs | Phase 2 | 12 | 9 | 0 | 0 | 0 | 3 |
| Catalogs | Phase 3 | 31 | 24 | 0 | 0 | 0 | 7 |
| Catalogs | Phase 4 | 11 | 8 | 0 | 0 | 0 | 3 |
| Catalogs | Phase 5 | 6 | 0 | 0 | 0 | 0 | 6 |

### Inventory totals and acceptance families

| Primary inventory | Total | Complete | Partial | Unverified | Outstanding | Blocked |
| --- | --- | --- | --- | --- | --- | --- |
| Requirements | 165 | 109 | 0 | 0 | 0 | 56 |
| Acceptance | 47 | 35 | 0 | 0 | 0 | 12 |
| Catalogs | 104 | 74 | 0 | 0 | 0 | 30 |
| All primary rows | 316 | 218 | 0 | 0 | 0 | 98 |

| Acceptance family | Total | Complete | Partial | Unverified | Outstanding | Blocked |
| --- | --- | --- | --- | --- | --- | --- |
| TRF | 12 | 12 | 0 | 0 | 0 | 0 |
| MTR | 3 | 3 | 0 | 0 | 0 | 0 |
| POL | 3 | 1 | 0 | 0 | 0 | 2 |
| SWP | 21 | 14 | 0 | 0 | 0 | 7 |
| GUI | 4 | 2 | 0 | 0 | 0 | 2 |
| PLG | 4 | 3 | 0 | 0 | 0 | 1 |

Toggle supplement: 30 = 26 Complete + 0 Partial + 0 Unverified + 0 Outstanding + 4 Blocked, recomputed from the toggle rows by cycle `switch-catalogue`, which sets `governor.enabled`, `meter.enabled`, `traffic.enabled` and the three `traffic.detect_*` keys Complete and `startup.daemon`, `startup.desktop` and `notifications.cleanup` Blocked on EXTERNAL items only (the fourth Blocked row is `notifications.critical_pressure`). Governor clause supplement: 8 = 7 Complete + 1 Blocked (§7.3 L625, Windows and Linux). Before that, cycle `phase-4-closeout` closed `diagnostics.local` (cycle `phase-4-traffic-polish` set `notifications.critical_pressure` Blocked on its EXTERNAL item; earlier: cycle `phase-4-learning-foreground` closed `traffic.foreground_priority` and `traffic.start_rate_control`; cycle `phase-3-sweep-foundation` closed the six §15.5 sweep and telemetry keys; cycle `phase-4-self-tuning` closes `learning.enabled` and `traffic.adaptive` and sets `traffic.start_rate_control` Partial). Governor native supplement: 15/15 focused groups Complete. Desktop experience supplement: 13/13 deterministic cases Complete. These supplements overlap evidence and are deliberately excluded from the 316-row sum.

### Current-cycle completion delta

Update `partial-reclassification-2026-12-08` moves the last four Partial rows to Blocked on the owner's ruling that their open cases are external conditions; see the [reclassification outcome](#partial-row-reclassification-outcome). It adds no test or evidence and runs no external case. Requirements Phase 1 moves from 32 Complete, 1 Partial, 0 Pending and 1 Blocked to 32 Complete, 0 Partial, 0 Pending and 2 Blocked of 34 (POL-003); Requirements Phase 2 from 17, 1, 0 and 6 to 17, 0, 0 and 7 of 24 (VND-009); Requirements Phase 3 from 27, 1, 0 and 27 to 27, 0, 0 and 28 of 55 (SAFE-006); Catalogs Phase 1 from 25, 1, 0 and 1 to 25, 0, 0 and 2 of 27 (MET-007). Acceptance is unchanged. Phase 1 overall moves from 67/2/0/2 to 67/0/0/4 of 71, Phase 2 from 32/1/0/10 to 32/0/0/11 of 43 and Phase 3 from 66/1/0/41 to 66/0/0/42 of 108. All primary rows are 218 Complete, 0 Partial, 0 Unverified, 0 Outstanding and 98 Blocked of 316.

Cycle `switch-catalogue` sets the nine selected §15.5 toggle rows and four Governor clause rows from named passing tests; see the [integration outcome](#switch-catalogue-integration-outcome). The 316 primary rows change only through R-018 (Catalogs, Phase 0), which moves Partial → Blocked because an existing test builds and launches the native desktop binary (item 2); only its EXTERNAL multi-OS smoke remains. Catalogs Phase 0 moves from 8 Complete, 1 Partial, 0 Pending and 8 Blocked to 8 Complete, 0 Partial, 0 Pending and 9 Blocked of 17. Phase 0 overall moves from 22/1/0/17 to 22/0/0/18 of 40. Phases 1-5 are unchanged. All primary rows are 218 Complete, 4 Partial, 0 Unverified, 0 Outstanding and 94 Blocked of 316.

Cycle `phase-4-closeout` sets five Phase 4 rows and the §15.5 switch row `diagnostics.local` from named passing tests; see the [integration outcome](#phase-4-closeout-integration-outcome). Requirements Phase 4 moves from 20 Complete, 2 Partial, 0 Pending and 7 Blocked to 21 Complete, 0 Partial, 0 Pending and 8 Blocked of 29: NFR-011 Partial → Complete; NFR-006 Partial → Blocked (item 3 EXTERNAL). Catalogs Phase 4 moves from 6 Complete, 1 Partial, 2 Pending (2 Unverified, 0 Outstanding) and 2 Blocked to 8 Complete, 0 Partial, 0 Pending and 3 Blocked of 11: MET-029 Pending/Unverified → Complete, R-015 Partial → Complete, G-04 Pending/Unverified → Blocked (item 2 EXTERNAL). Acceptance Phase 4 is unchanged. Phase 4 overall moves from 28 Complete, 3 Partial, 2 Pending and 11 Blocked to 31 Complete, 0 Partial, 0 Pending and 13 Blocked of 44. Phases 0-3 and 5 are unchanged. All primary rows are 218 Complete, 6 Partial, 2 Unverified, 7 Outstanding and 83 Blocked of 316. DEC-004 and AT-GUI-01 (Phase 0, Blocked) keep their status; only their evidence text and cycle change, because the window close they cite now destroys the WebView.

Cycle `phase-4-learning-foreground` sets ten Phase 4 rows and two §15.5 switch rows from named passing tests; see the [integration outcome](#phase-4-learning-and-foreground-integration-outcome). Requirements Phase 4 moves from 9 Complete, 6 Partial, 13 Pending (0 Unverified, 13 Outstanding) and 1 Blocked to 15 Complete, 4 Partial, 5 Pending (0 Unverified, 5 Outstanding) and 5 Blocked of 29: POL-008, TRF-022, POL-011, POL-012, POL-009 and MTR-017 → Complete; TRF-010 and POL-014 Partial → Blocked; MTR-016 and POL-013 Pending → Blocked, each with only its EXTERNAL item left. Acceptance and Catalogs Phase 4 are unchanged. Phase 4 overall moves from 17 Complete, 7 Partial, 15 Pending and 5 Blocked to 23 Complete, 5 Partial, 7 Pending and 9 Blocked of 44. Phases 0-3 and 5 are unchanged. All primary rows are 210 Complete, 11 Partial, 4 Unverified, 12 Outstanding and 79 Blocked of 316.

Cycle `phase-4-self-tuning` sets all 20 selected Phase 4 rows Complete or Blocked and four other Phase 4 rows from named passing tests; see the [integration outcome](#phase-4-self-tuning-integration-outcome). Phase 4 moves from 0 Complete, 15 Partial, 29 Pending and 0 Blocked to 17 Complete, 7 Partial, 15 Pending and 5 Blocked of 44. Requirements Phase 4: 9, 6, 13 (0 Unverified, 13 Outstanding), 1 of 29; Acceptance Phase 4: 2, 0, 0, 2 of 4; Catalogs Phase 4: 6, 1, 2 (2 Unverified, 0 Outstanding), 2 of 11. Phases 0-3 and 5 are unchanged.

Cycle `phase-3-closeout` sets six Phase 3 rows from named passing tests; see the [integration outcome](#phase-3-closeout-integration-outcome) and the [closeout record](closing.md#phase-3-closeout). Requirements Phase 3 moves from 27 Complete, 2 Partial, 3 Pending and 23 Blocked to 27 Complete, 1 Partial, 0 Pending (0 Unverified, 0 Outstanding) and 27 Blocked of 55: SWP-024, SWP-025 and NFR-008 Pending/Outstanding → Blocked and NFR-021 Partial → Blocked, each with only EXTERNAL items left. Acceptance Phase 3 moves to 15 Complete, 0 Partial, 0 Pending and 7 Blocked of 22: AT-GUI-03 Pending/Outstanding → Complete. Catalogs Phase 3 moves to 24 Complete, 0 Partial, 0 Pending and 7 Blocked of 31: G-06 Pending/Outstanding → Blocked. Phase 3 overall moves from 65 Complete, 2 Partial, 5 Pending and 36 Blocked to 66 Complete, 1 Partial, 0 Pending and 41 Blocked of 108; Phases 0, 1, 2, 4 and 5 are unchanged. The scope and inventory tables above are recomputed from the rows (they had not been refreshed by cycle `phase-3-conversation-cache`): all primary rows are 187 Complete, 21 Partial, 4 Unverified, 34 Outstanding and 70 Blocked of 316. The toggle supplement is unchanged.

The earlier cycle `phase-3-owned-resources` (Worktree, browser and process Sweeper kinds) sets 46 Phase 3 rows from named passing tests; see the [integration outcome](#phase-3-owned-resources-integration-outcome) and the [owned-resources record](closing.md#phase-3-owned-resources). Requirements Phase 3 moves to 18 Complete, 2 Partial, 19 Pending (0 Unverified, 19 Outstanding) and 16 Blocked of 55: SWP-004, SWP-009, SWP-010, SWP-011, SWP-012, SWP-017, SWP-022, SAFE-004, SAFE-005, SAFE-014, NFR-015 and NFR-025 Pending/Outstanding → Complete; SWP-002, SWP-003, SWP-005, SWP-006, SWP-007, SWP-008, SWP-018, SWP-021 and SAFE-003 Pending/Outstanding → Blocked and SAFE-002 Partial → Blocked, each with only EXTERNAL items left; SAFE-006 Pending/Outstanding → Partial (Remaining: item 4). Acceptance Phase 3 moves to 13 Complete, 0 Partial, 3 Pending and 6 Blocked of 22: AT-SWP-05, 06, 07, 09, 10, 11 and 13 → Complete; AT-SWP-01, 02, 03, 04 and 14 → Blocked. Catalogs Phase 3 moves to 16 Complete, 1 Partial, 11 Pending (0 Unverified, 11 Outstanding) and 3 Blocked of 31: DEC-016, DEC-017, ADR-007, MET-011, MET-012, MET-021, MET-022, R-008, R-009 and R-011 Pending/Outstanding → Complete and DEC-019 Partial → Complete. Phase 3 overall moves from 17 Complete, 4 Partial, 77 Pending and 10 Blocked to 47 Complete, 3 Partial, 33 Pending and 25 Blocked of 108; Phases 0, 1, 2, 4 and 5 are unchanged. All primary rows are 168 Complete, 23 Partial, 4 Unverified, 67 Outstanding and 54 Blocked of 316. The toggle supplement is unchanged.

The earlier cycle `phase-3-headless-sweeper` moved SAFE-013 (Requirements) from Pending/Outstanding to Complete, NFR-018 (Requirements) from Partial to Blocked with only EXTERNAL item 4 (Windows/WSL) remaining, and MET-018 and MET-020 (Catalogs) from Pending/Outstanding to Complete. Requirements Phase 3 is 6 Complete, 2 Partial, 41 Pending (0 Unverified, 41 Outstanding) and 6 Blocked of 55. Acceptance Phase 3 is unchanged at 6 Complete, 0 Partial, 15 Pending and 1 Blocked of 22. Catalogs Phase 3 is 5 Complete, 2 Partial, 21 Pending (0 Unverified, 21 Outstanding) and 3 Blocked of 31. Phase 3 overall moves from 14 Complete, 5 Partial, 80 Pending and 9 Blocked to 17 Complete, 4 Partial, 77 Pending and 10 Blocked of 108; Phases 0, 1, 2, 4 and 5 are unchanged. All primary rows are 138 Complete, 24 Partial, 4 Unverified, 111 Outstanding and 39 Blocked of 316. See the [headless Sweeper record](closing.md#phase-3-headless-sweeper).

The earlier Phase 2 packages and SDK integration moved VND-017 (Requirements) from Pending/Outstanding to Complete, VND-003 and VND-016 (Requirements) from Pending/Outstanding to Blocked with only EXTERNAL item 3 or 2 remaining, and VND-013 (Requirements) from Pending/Outstanding to Blocked under rule B, its only item being EXTERNAL. Requirements Phase 2 is 17 Complete, 1 Partial, 0 Pending (0 Unverified, 0 Outstanding) and 6 Blocked of 24. Acceptance Phase 2 is unchanged at 6 Complete, 0 Partial, 0 Pending and 1 Blocked of 7, and Catalogs Phase 2 at 9 Complete, 0 Partial, 0 Pending and 3 Blocked of 12. Phase 2 overall is 32 Complete, 1 Partial, 0 Pending and 10 Blocked of 43; Phase 0 (22, 1, 0, 17 of 40) and Phase 1 (67, 2, 0, 2 of 71) are unchanged. All primary rows are 121 Complete, 25 Partial, 4 Unverified, 137 Outstanding and 29 Blocked of 316. See the [integration record](closing.md#phase-2-packages-and-sdk-integration).

The earlier Phase 2 vendor adapters integration moved VND-002 and VND-005 (Requirements) from Partial to Complete, VND-009 (Requirements) from Pending/Outstanding to Partial, with items 1-2 remaining for Kiro, which documents no tool-call id, AT-PLG-01 (Acceptance) from Pending/Outstanding to Complete, DEC-002 and G-03 (Catalogs) from Pending/Outstanding to Complete, ADR-001 (Catalogs) from Partial to Complete, DEC-021 (Catalogs) from Pending/Outstanding to Blocked with only EXTERNAL item 1 remaining, and DEC-024 (Catalogs) from Partial to Blocked with only EXTERNAL item 2 remaining. Requirements Phase 2 was then 16 Complete, 1 Partial, 4 Pending (0 Unverified, 4 Outstanding) and 3 Blocked of 24. Acceptance Phase 2 was 6 Complete, 0 Partial, 0 Pending and 1 Blocked of 7. Catalogs Phase 2 was 9 Complete, 0 Partial, 0 Pending and 3 Blocked of 12. Phase 2 overall was 31 Complete, 1 Partial, 4 Pending and 7 Blocked of 43; Phase 0 (22, 1, 0, 17 of 40) and Phase 1 (67, 2, 0, 2 of 71) were unchanged. See the [integration record](closing.md#phase-2-vendor-adapters-integration).

The earlier Phase 2 fallback grades and plugin trust integration moved ADR-006, ADR-013 and R-001 (Catalogs) from Pending/Outstanding to Complete, R-016 (Catalogs) from Partial to Complete, R-002 (Catalogs) from Pending/Outstanding to Blocked with only EXTERNAL item 2 remaining, and AT-PLG-02 (Acceptance) from Pending/Outstanding to Blocked with only EXTERNAL item 3 remaining. Requirements Phase 2 was then unchanged at 14 Complete, 2 Partial, 5 Pending and 3 Blocked of 24. Acceptance Phase 2 was 5 Complete, 0 Partial, 1 Pending (0 Unverified, 1 Outstanding) and 1 Blocked of 7. Catalogs Phase 2 was 6 Complete, 2 Partial, 3 Pending (0 Unverified, 3 Outstanding) and 1 Blocked of 12. Phase 2 overall was 25 Complete, 4 Partial, 9 Pending and 5 Blocked of 43; Phase 0 (22, 1, 0, 17 of 40) and Phase 1 (67, 2, 0, 2 of 71) were unchanged. See the [integration record](closing.md#phase-2-fallback-grades-and-plugin-trust-integration).

The earlier Phase 2 vendor-lifecycle integration moved VND-007, VND-008, VND-012, VND-014 and VND-015 (Requirements) from Pending/Outstanding to Complete, VND-010 and VND-011 (Requirements) from Pending/Outstanding to Blocked with only their EXTERNAL item 2 remaining, and AT-PLG-03 (Acceptance) from Partial to Complete. Requirements Phase 2 was then 14 Complete, 2 Partial, 5 Pending (0 Unverified, 5 Outstanding) and 3 Blocked of 24. Acceptance Phase 2 was 5 Complete, 0 Partial, 2 Pending and 0 Blocked of 7. Catalogs Phase 2 was unchanged at 2 Complete, 3 Partial, 7 Pending and 0 Blocked of 12. Phase 2 overall was 21 Complete, 5 Partial, 14 Pending and 3 Blocked of 43; Phase 0 (22, 1, 0, 17 of 40) and Phase 1 (67, 2, 0, 2 of 71) were unchanged. G-03, ADR-006 and R-001 kept their status then. See the [integration record](closing.md#phase-2-vendor-lifecycle-integration).

The earlier Phase 2 vendor-catalogue integration moved VND-001, VND-004, VND-006 and TRF-019 (Requirements), AT-PLG-04 (Acceptance) and R-006 (Catalogs) from Pending/Outstanding to Complete. Requirements Phase 2 was then 9 Complete, 2 Partial, 12 Pending (0 Unverified, 12 Outstanding) and 1 Blocked of 24. Acceptance Phase 2 was 4 Complete, 1 Partial, 2 Pending and 0 Blocked of 7. Catalogs Phase 2 was 2 Complete, 3 Partial, 7 Pending and 0 Blocked of 12. Phase 2 overall was 15 Complete, 6 Partial, 21 Pending and 1 Blocked of 43. That update also corrected the scope row for Catalogs Phase 1 to 25 Complete and 1 Partial, matching the validator counts and the Phase 1 summary (67, 2, 0, 2); the earlier scope row still read 24 and 2. See the [integration record](closing.md#phase-2-vendor-catalogue-integration).

The earlier Phase 2 detector-catalogue integration moved DET-003 and DEC-011 Partial → Complete, DET-010 and DET-013 Pending/Outstanding → Complete and DET-015 Pending/Unverified → Complete. Requirements Phase 2 was then 5 Complete, 2 Partial, 16 Pending (0 Unverified, 16 Outstanding) and 1 Blocked of 24; Catalogs Phase 2 was 1 Complete, 3 Partial, 8 Pending and 0 Blocked of 12; Phase 2 overall was 9 Complete, 6 Partial, 27 Pending and 1 Blocked of 43. See the [integration record](closing.md#phase-2-detector-catalogue-integration).

The earlier fairness and savings integration moved TRF-013 and DEC-010 Partial → Complete. Phase 1 was then 66 Complete, 3 Partial, 0 Pending and 2 Blocked of 71, and Phase 0 was 22 Complete, 1 Partial, 0 Pending and 17 Blocked of 40. See the [integration outcome](#phase-1-fairness-and-savings-integration-outcome) for the later passing runner check and the required validation of this subsequent delivery.

The earlier hook, disk and writer integration moved AT-TRF-01, MTR-001 and R-014 Partial → Complete. At that stage Phase 1 was 64 Complete, 5 Partial, 0 Pending and 2 Blocked of 71. See the [historical outcome](#phase-1-hook-disk-and-writer-integration-outcome).

Previous attribution integration moved eight selected rows Partial → Complete and DET-014 and AT-MTR-02 Pending → Complete. Phase 1 was 61 Complete, 8 Partial, 0 Pending and 2 Blocked of 71. See the [historical outcome](#phase-1-attribution-integration-outcome).

Previous Phase 1 meter and policy integration: in Phase 1, MTR-002, MTR-004, MTR-008, MTR-018, DET-012, TRF-015, POL-001, POL-004, MET-002, MET-003, MET-004, MET-013, MET-015, MET-017 and DEC-013 move Partial → Complete; MTR-009, MTR-014, NFR-023, MET-005, MET-009, MET-010 and MET-026 move Pending/Unverified → Complete; MTR-003 moves Partial → Blocked on its external case 3. Requirements Phase 1 is now 25 Complete, 7 Partial, 1 Pending and 1 Blocked; Acceptance Phase 1 is unchanged at 7, 2, 1 and 0; Catalogs Phase 1 is 19 Complete, 7 Partial, 0 Pending and 1 Blocked. Phase 1 is 51 Complete, 16 Partial, 2 Pending and 2 Blocked of 71; Phase 0 is unchanged at 22, 1, 0 and 17 of 40; all primary rows are 77 Complete, 46 Partial, 7 Unverified, 166 Outstanding and 20 Blocked. See [that evidence](#phase-1-meter-and-policy-integration-evidence).

Previous Phase 1 resilience integration: in Phase 1, TRF-009, NFR-009, AT-TRF-09, AT-TRF-10, ADR-014, MET-024 and MET-025 move Partial → Complete, and MET-001, MET-006 and MET-008 move Pending/Unverified → Complete; MTR-001 keeps Partial with case 3 open. Requirements Phase 1 is now 14 Complete, 16 Partial and 4 Pending; Acceptance Phase 1 is 7 Complete, 2 Partial and 1 Pending; Catalogs Phase 1 is 8 Complete, 14 Partial, 4 Pending (all Unverified) and 1 Blocked. Phase 1 is 29 Complete, 32 Partial, 9 Pending and 1 Blocked of 71; Phase 0 is unchanged at 22 Complete, 1 Partial, 0 Pending and 17 Blocked of 40; all primary rows are 55 Complete, 62 Partial, 14 Unverified, 166 Outstanding and 19 Blocked. No row in Phases 0, 2, 3, 4 or 5 changed. See [current evidence](#phase-1-resilience-integration-evidence).

Previous Phase 1 entry integration: in Phase 0, NFR-001, NFR-003, NFR-004 and NFR-005 move Pending/Unverified → Complete; NFR-002 and R-004 move Pending/Unverified → Blocked on their recorded external case; NFR-022 (Unverified) and DET-002 (Outstanding) hold external cases only and move Pending → Blocked. In Phase 1, AT-TRF-05, AT-TRF-06, AT-TRF-08, TRF-001, TRF-006 and AT-MTR-01 move Partial → Complete and R-003 moves Partial → Blocked on its external case. Requirements Phase 0 was then 12 Complete, 0 Partial, 0 Pending and 7 Blocked; Catalogs Phase 0 was 8 Complete, 1 Partial (R-018), 0 Pending and 8 Blocked; Acceptance Phase 0 was unchanged. Requirements Phase 1 was 12 Complete, 18 Partial and 4 Pending; Acceptance Phase 1 was 5 Complete, 4 Partial and 1 Pending; Catalogs Phase 1 was 2 Complete, 17 Partial, 7 Pending and 1 Blocked. Phase 0 was 22 Complete, 1 Partial, 0 Pending and 17 Blocked of 40, Phase 1 was 19 Complete, 39 Partial, 12 Pending and 1 Blocked of 71, and all primary rows were 45 Complete, 69 Partial, 17 Unverified, 166 Outstanding and 19 Blocked. No row in Phases 2, 3, 4 or 5 changed. See [that evidence](#phase-1-entry-integration-evidence).

Previous Phase 0 locality and desktop integration: DEC-003, DEC-004, DEC-012, DEC-022, G-02, ADR-002, ADR-005, AT-GUI-01 and AT-GUI-04 moved Partial → Blocked on their recorded external cases; AT-TRF-03, AT-TRF-12 and DET-016 moved Pending/Outstanding → Complete; DET-011 moved Pending/Outstanding → Blocked on its external WSL case. Catalogs Phase 0 was then 8 Complete, 1 Partial (R-018), 1 Pending and 7 Blocked; Acceptance Phase 0 was 2 Complete and 2 Blocked; Requirements Phase 0 was unchanged. Requirements Phase 2 was 1 Complete, 3 Partial, 19 Pending and 1 Blocked; Acceptance Phase 2 was 3 Complete, 1 Partial and 3 Pending. Phase 0 was 18 Complete, 1 Partial, 8 Pending and 13 Blocked of 40, Phase 2 was 4 Complete, 8 Partial, 30 Pending and 1 Blocked of 43, and all primary rows were 35 Complete, 76 Partial, 24 Unverified, 167 Outstanding and 14 Blocked. No Unverified row changed, and no row in Phases 1, 3, 4 or 5 changed. See [that evidence](#phase-0-locality-and-desktop-integration-evidence).

Previous Phase 0 Reaper safety integration: SAFE-001, NFR-010 and R-007 moved Partial → Complete, and SAFE-007 moved Partial → Blocked on its external cross-account case. Requirements Phase 0 was then 8 Complete, 0 Partial, 7 Pending and 4 Blocked; Catalogs Phase 0 was 8 Complete, 8 Partial and 1 Pending. Phase 0 was 18 Complete, 10 Partial, 8 Pending and 4 Blocked of 40, and all primary rows were 32 Complete, 85 Partial, 24 Unverified, 171 Outstanding and 4 Blocked. See [that evidence](#phase-0-reaper-safety-integration-evidence).

Previous Phase 0 closure integration: DET-001 and AT-TRF-02 became Complete; DET-005, SAFE-008 and NFR-007 became Blocked on their numbered external cases. AT-TRF-02 moved Partial → Complete under the operator's shell-state ruling; all primary rows were then 29 Complete, 89 Partial, 24 Unverified, 171 Outstanding and 3 Blocked. See [that evidence](#phase-0-closure-integration-evidence). The older endpoint-capture assessment is historical.

Previous remote-locality integration: **Selected rows Complete: 3 of 7** (DET-006, DET-007 and AT-TRF-11). The four retained Partial rows state their remaining gaps. The accepted committed baseline is `46255c67225a62c364e4bb1b53f92d7c57b34c9c` (tree `0847231c44f8ed20000c51a437a66a36b011187a`); this integration Actor inspected snapshot `f620f40a9194e0b3519368a7d64de1549873d4fd` (tree `283ba177db591ec812428c99e599bddee7656427`), which contains the lane overlay. Its test and documentation edits are uncommitted on that snapshot. The cited lane checks predate these edits. A prior runner full run reported failures in `cleared_child_environment_retains_the_coverage_destination` and `robustness::queued_cli_waits_through_real_sqlite_busy_then_starts_after_release`; each passed in isolation. Final-input runner checks and container health remain unverified.

The preceding test-performance integration changed evidence and cycle text only. The earlier agent-hooks cycle changed VND-002, VND-005 and AT-PLG-03 from Pending/Outstanding to Partial, adding no Complete rows. At its end the counts were Requirements 165 (13 Complete, 44 Partial, 108 Pending), Acceptance 47 (1 Complete, 15 Partial, 31 Pending), Catalogs 104 (9 Complete, 38 Partial, 57 Pending), and all 316 rows (23 Complete, 97 Partial, 196 Pending, 0 Blocked). Pending comprised 24 Unverified and 172 Outstanding. Earlier native-tool-family and Python deltas below are historical.

The Python cycle `python-tests-2026-11-15` compares the matrix with accepted HEAD `6b94c0bd3b309ae7b5d7ce4c3ebef50b62b5e85c`. It changes evidence/cycle text for DET-003/004/008, TRF-001/002/005, AT-TRF-01/05/06/07/09/10, DEC-011 and G-04. **No ID, declaration, primary phase, status, assessment or reciprocal requirement/AT mapping changes.** DET-003 and TRF-001 retain Partial; DET-004/008 and TRF-002/005 retain their existing supported-behavior Complete status. The full-language/full-vendor/product obligations remain open.

At the end of that Python cycle, all 18 inventory/phase summaries, six acceptance-family summaries, derived Pending splits and inventory totals remained unchanged: Requirements **165 = 13 Complete + 42 Partial + 11 Unverified + 99 Outstanding**; Acceptance **47 = 1 Complete + 14 Partial + 1 Unverified + 31 Outstanding**; Catalogs **104 = 9 Complete + 38 Partial + 12 Unverified + 45 Outstanding**. Overall **316 = 23 Complete + 94 Partial + 24 Unverified + 175 Outstanding**, with zero Blocked. Pending totals remain 110/32/57 (199 overall). Existing toggle/Governor/experience supplement counts also remain unchanged. The four paired scenarios and two execution surfaces add evidence only; they add zero primary completions or inventory rows. Final-input coverage and independent QA remain downstream of this documentation update.

### Agent-hooks integration coverage repair handoff

The accepted committed baseline is `7f9987c1c26ff72fb010c773e3cfc4995a8daacc`, tree `0b3e6582cba0eb228e7b6c7f2c621a11ab29bd4f`. The preceding attempt inspected Actor snapshot `b821d9622f52c9d32652850ba7c712ed86331dfd`, tree `30ef347d790afc38a016ead82a382b7ed31ec5ce`. The current Actor started from snapshot `e464b3ba9cffd3a28ac4bfa5dd06c23dce80c596`, tree `4389124c4e76fb37dcfc2e39a6b2d2136d5729c0`; both snapshots include prior deliveries and are distinct from the baseline. Current task edits are uncommitted pending integration.

On the runner's input digest `8959359416b021b1d8e420ba54ec60663d6752942d6cfa33664bfadd6a7bb64b`, the 2026-11-17 17:53Z workspace command exited zero in 1,125.673 seconds and its log records both daemon and registered-bridge agent-event orders passing. These are fixture-level results for the earlier pass-through handlers; live vendor compatibility is unverified. The duration exceeds the six-minute goal. The runner's 18:14Z coverage report on that input showed all eleven crate floors above 80%, but the 18:40Z harness reuse failed with `COVERAGE: incomplete native tests` because the native log recorded ignored entries. These measurements predate this attempt's edits and are not final-input passes.

The preceding attempt found the three prior stray `default_*.profraw` paths ending `89361`, `35847` and `14391` absent from its Actor checkout and the source mission workspace. The forwarding and input-identity guard remain in the snapshot. That attempt reported the source mission workspace's `av.yaml` inaccessible; the current Actor's file also returned `Operation not permitted`. Configured target health is unconfirmed.

The preceding attempt changed the shared integration workers to ordinary test registrations activated by a private per-invocation token and socket handshake, with completion markers and owned-child watchdogs. Its Claude and Cursor fixture workers remained ignored. Under the 19:55Z ruling, the current repair converts `claude_fixture_child` and `cursor_worker` to ordinary registrations, removes their drivers' `--ignored` arguments, and uses the same private handshake. Each driver checks a completion marker written only after its selected scenario and assertions finish, including both concurrent Cursor installers. The runner must repeat final-input coverage and same-input harness reuse. The runner also owns combined integration, desktop checks, clean workspace verification, post-workspace hygiene and evidence caps. The existing independent `qa.md` remains the once-written report of its reviewed snapshot under the 19:55Z ruling; it is not refreshed after this repair. No primary row status or phase count changes in this repair.

The coverage test's direct Git probe now has a diagnostic watchdog and retains its case on failure. Its separately owned setup helper, `scripts/harness/coverage-reuse-fixture.ts`, still launches `git init` and `git add` through `Bun.spawnSync` without a timeout; the wave integrator should add a diagnostic timeout there as well. This attempt does not edit that shared helper.

The preceding repair used `oma-backend` and changed test-only shared worker and child-process helpers, CLI/daemon/desktop fixture registrations, the coverage accounting test, and this traceability handoff. It changed no frozen production adapter or dispatcher interface. Its Actor checks reported workspace fmt and Clippy passing; the CLI binary target passed 20 with none ignored, the CLI unit target passed 111 with none ignored, and two individually selected daemon worker-parent tests passed with their completion markers. Its focused Claude target passed 12 with one ignored and Cursor passed 29 with one ignored. Its accounting and traceability Bun tests passed 61 tests. These are historical checks, not final-input verification. The current repair preserves the existing QA report and leaves the runner's final-input checks outstanding.

The earlier Actor's checks with `oma-backend`: workspace fmt and Clippy passed; Clippy emitted nonfatal `ts-rs` attribute-parsing notices. `cargo test -p arc-cli --test agent_hooks_claude --test agent_hooks_cursor` passed 13/13 and 30/30, both with zero ignored; their test binaries reported 0.68 and 0.60 seconds. Each target also passed in a separate invocation, in 0.63 and 0.55 seconds respectively. Selecting each worker with a forged ambient token and invalid scenario passed without activating its body. The two traceability Bun test files passed 29/29 and `bun scripts/requirements/traceability.ts` reconciled all 316 rows. That snapshot's `contract.md` and `qa.md` measured 7,934 and 7,951 bytes. These checks do not establish final-input coverage or the runner's required combined checks.

The operator's 19:55Z handoff reports an earlier clean workspace run in 1,055 seconds and coverage collection passing, followed by the harness rejecting the two ignored vendor workers repaired here. That workspace time exceeds the six-minute mission goal; the operator deferred the performance target for lane acceptance. Those runner results predate the current edits and do not establish final-input coverage reuse.

The earlier Actor reported both `claude` and `cursor` entrypoints on its PATH. Their presence did not establish a supported vendor execution surface or approval behavior on that earlier input. Current bounded rewrites are described above; live vendor acceptance remains unverified.

#### Retained predecessor deltas

Cycle 22 reliability recovery retains primary row statuses until final-input gates and independent QA. The focused native calibration supersedes the earlier AT-MTR-01 statement that no workload ran; it does not close unrelated attribution or platform obligations. Recounted totals remain Requirements 165 (13 Complete, 42 Partial, 110 Pending), Acceptance 47 (1 Complete, 14 Partial, 32 Pending), Catalogs 104 (9 Complete, 38 Partial, 57 Pending), with zero Blocked. All 18 primary phase summaries reconcile under the simplified ID/count validator; evidence wording and provenance no longer determine validity. Final gate ownership remains task-2 of cycle 22.

The retained Governor-cycle accepted baseline `08e7e526cce7e03ca9264afc926ed2e878dfde6d` had no row-level traceability matrix, so its numerical historical net status promotion remains unverified. Its task-5 native/UI inventories were executed in Governor task-8: +15 native groups and +13 experience cases in Phase 1, separate overlapping inventories rather than 28 unique tests. Those historical case inventories and receipts are preserved.

The Bun-script cycle `traffic-bun-scripts-2026-11-14` compares this document with mission accepted HEAD `5578e69fc63ada7a73190f5681e7960da17969f7`. **Supported Bun-script slice only:** the six named requirement rows and directly associated AT-TRF-01 evidence change; every other primary/supplemental row, ID, mapping and acceptance inventory is preserved. Task-9's actual macOS observations cover real Bun/Vite builds, Bun tests, Biome checks, tsc --noEmit and repository desktop delegations. The [workspace execution receipt](.arc-verify/traffic-bun-scripts/integration.json#/nativeIntegration/checkReceipts/5), [compact native observations](.arc-verify/traffic-bun-scripts/integration.json#/nativeIntegration/scenarios) and [task-10 reconciliation](.arc-verify/traffic-bun-scripts/integration.json#/traceability) bind this update to delivered tests, not predecessor gate results. There are 18 native cases, 33 job IDs checked through the registered bridge and 10 further daemon diagnostic IDs; these are overlapping observations, not additional inventory rows. Memory-budget isolation uses an injected permit estimate, not measured host-memory saturation.

DET-008 changes Pending/Unverified → Complete in Phase 0: Complete +1, Pending/Unverified −1. In Phase 1, DET-004/TRF-002/TRF-003 change Partial → Complete (+3 Complete, −3 Partial), while DET-009 changes Pending/Unverified → Partial (+1 Partial, −1 Pending/Unverified). DET-003 and AT-TRF-01 retain Partial. Thus Requirements move from **9/44/13/99/0 to 13/42/11/99/0** and all 316 primary rows from **19/96/26/175/0 to 23/94/24/175/0** in Complete/Partial/Unverified/Outstanding/Blocked order. Acceptance/catalog totals, Phase 2–5 counts, all inventory sizes and every Outstanding/Blocked count remain unchanged. The table's four new Complete requirement IDs certify the stated four behaviors on the supported implementation; broader languages, general workspace/fan-out analysis, vendor Hooks and entire-phase completion remain incomplete. Six final gates, coverage floors/reuse and independent QA remain downstream; current repair checks and remaining risks are recorded in the [task-10 reconciliation](.arc-verify/traffic-bun-scripts/integration.json#/traceability). This curation adds no validator.

| Primary phase | Cycle Complete requirements | Cycle Complete acceptance | Cycle Complete catalogs | New full requirement IDs claimed | New full acceptance IDs claimed | New full catalog IDs claimed | New Governor native groups | New desktop experience cases |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Phase 0 | 3 | 0 | 7 | 1 | 0 | 0 | 0 | 0 |
| Phase 1 | 10 | 1 | 2 | 3 | 0 | 0 | 15 | 13 |
| Phase 2 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Phase 3 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Phase 4 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Phase 5 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |

- Complete requirements: DET-004, DET-008, TRF-002, TRF-003 in the supported Bun-script update; retained Governor revalidation of TRF-004, TRF-005, TRF-007, TRF-008, TRF-018, MTR-005, MTR-006, SAFE-011, NFR-014.
- Complete acceptance revalidated: AT-TRF-07.
- Complete catalogs revalidated: DEC-001, DEC-005, DEC-006, DEC-007, DEC-008, DEC-009, ADR-011, MET-014, MET-016.

The additive schema/strict switch contract is introduced in task-5; runtime/client behavior and repairs are integrated in tasks 6–8. Task-13 changes only validator semantics/fixtures/evidence, adding zero production Governor completion groups. Task-9 adds the real 316-row document and resolves the missing-file prerequisite without changing any failed historical receipt. The unchanged required two-file execution remains task-10's responsibility.

## Receipt provenance and verification boundaries

| Evidence cycle/stage | Identity and retained artifact | What it establishes | Boundary retained |
| --- | --- | --- | --- |
| Desktop foundation, 2026-11-11 UTC / 2026-11-12 Sydney | [Historical final report](../../.arc-verify/desktop-foundation/final.md); [historical gates](../../.arc-verify/desktop-foundation/gates.json), accepted head `a9e7a31566e833dceeb82d6d75cd7c6a399583ab` | Prior desktop stack, deterministic lifecycle/credit contracts and its recorded eight-crate gate set. | Old inputs, old crate count, no current Governor or native GUI effect proof. Current desktop assertions cite task-8's actual rerun, not this historical gate result. |
| Memory-pressure predecessor, 2026-11-12 | [Historical final report](../../.arc-verify/memory-pressure/final.md); [historical gates](../../.arc-verify/memory-pressure/gates.json), accepted head `338631893b51b2e7cd4045e636bb1301ab4db955`, digest `629f0f10fdfe699fc134966e500574490593859951b50c9bbe40a40a3cf33ba0` | Prior first macOS POL-001/POL-003/POL-004 slice and its separate native/final/QA receipts. | No full POL/learning completion. The old final-gate pass does not certify the Governor tree; current pressure compatibility is separately rerun in task-8. |
| Governor task-5 freeze, governor-2026-11-13 | [Frozen contract](../../.arc-verify/governor/contract.md); accepted head `08e7e526cce7e03ca9264afc926ed2e878dfde6d` | Additive strict protocol-1 contract, migration 0006, pinned Rust-to-TS derivation, ownership and unchanged final commands. | Its original pending statements describe the freeze stage. Focused compilation is not runtime/final gate proof. |
| Governor task-8, governor-2026-11-13 | [Focused integration](../../.arc-verify/governor/integration.json); `/task8/inputs/finalComparison` matches 626 files with digest `089ce50470447232f274150794cee662da0ea1bf4beb39e585568810dd01ebc4` | Actual 15 native groups, 46 integration checks, 105 CLI checks, 81 IPC checks, 18 new Governor DOM/contract checks and 115 maintained desktop checks; original migrations match accepted bytes. | Focused dependency identity and receipts, not final all-input gates. Counts from overlapping commands are not summed. Zero coverage collections and no rendered/VoiceOver result. |
| Validator repair task-13 attempt 2, 2026-11-12T21:39:12Z | [Correction and receipts](../../.arc-verify/governor/integration.json#/task13RepairAttempt2); validator SHA `bca4c21674844f63b6970949ab9f5a59a0e02086400b06a31500b254a44eb193` | Final GREEN parser fixtures: 55 passed, exit 0. Failed/null/unexecuted receipts and contradictory link labels cannot establish completion; named cross-inventories and explained None are enforced. | Exact two-file command still exited 1: 55 parser passes and one missing-document failure. This is not a passing matrix check. |
| Task-9 documentation, governor-2026-11-13 | This file, source inventory/phase counts and read-only format/reference inspection. | The absent matrix is now delivered at a non-ignored path with all actual IDs, evidence boundaries and arithmetic. | No implementation/test/gate configuration edit, native test, native gate, coverage collection or screen interaction. Formal two-file success is downstream. |
| Python tasks 2–5 and task-6 curation, python-tests-2026-11-15 | [Frozen contract](../../.arc-verify/python-tests/contract.md), [retained gates](../../.arc-verify/python-tests/gates.json), [retained QA](../../.arc-verify/python-tests/qa.json), [command guidance](../managed-exec.md#python-test-commands); accepted HEAD `6b94c0bd3b309ae7b5d7ce4c3ebef50b62b5e85c` | Delivered bounded Python classification, native/registered offline execution, four mixed TEST pairs and compatibility/recovery fixtures support the evidence-only row update above. | Focused dependency receipts and source inspection; final Python gates/coverage and independent QA are pending. Native fixtures establish correctness, not responsiveness, adoption or profitability. No native check is rerun by this curator. |

Task-13's 55-passing/one-failing two-file receipt is preserved under `/task13RepairAttempt2/checks/required-two-file` and `/task13RepairAttempt2/repositoryPrerequisite`. It predates this document. It must not be relabeled passed. Its only recorded repository failure was ENOENT for this owned file. Source/specification links cannot erase that failure, and the corrected validator is a format/inventory check rather than a proof system.

## Final verification handoff and remaining scope

Historical Python handoff (retained from its curation stage): [gates.json](../../.arc-verify/python-tests/gates.json) and [qa.json](../../.arc-verify/python-tests/qa.json) are **forthcoming destinations, not produced verdicts or current passing evidence** at task-6 delivery. Task-7, the exclusive backend gate owner, receives these two documents only for necessary final-evidence corrections. It consumes applicable current-input AV integrationCheck successes without duplicate successful runs, retains all six frozen commands and affected desktop checks, completes final inputs before collecting coverage successfully once, and reuses that run's `reuse.json` through `ARC_COVERAGE_RECEIPT` in the unchanged harness with `SKIP_COVERAGE` unset. All eleven crates must independently reach 80% production-line coverage. The immutable Python contract is included in coverage identity; generated gates/QA are excluded. Independent `oma-qa` follows completed backend gates. Only `contract.md`, `gates.json` and `qa.json` belong under `.arc-verify/python-tests/`; this curation adds no validator or report file.

The exact document check remains:

```sh
bun test scripts/requirements/traceability-parser.test.ts scripts/requirements/traceability.test.ts
```

Task-7 owns the existing `bun scripts/requirements/traceability.ts` CLI and both test files above against this actual matrix, consuming matching AV successes where applicable; there is no skip, altered argv, acceptance weakening or replacement with prose counts. Affected build/smoke and final test execution retain the mission's 7200000 ms per-check allowance. The Curator runs no native gate or executable traceability/coverage check and performs no delivery outside the worktree. The Governor task-9/task-10 verification statements in the curation record below are retained historical evidence, not current Python gate claims.

Remaining broader release work is explicit in the rows: Sweeper/GC and safety execution, all thirty switch controls beyond the delivered master scheduling subset, eleven-vendor coverage/market installs, learning, Windows and broader tool families, signed distribution, real responsiveness/usability/idle-SLO measurements and complete metric attribution. No Actor/operator implementation choice is requested. Missing evidence is a handoff boundary, not invented authorization or external effect.

## Curation record

The following Governor task-9 record is historical; the current Python task-6 scope and handoff are described above.

Skill used: `oma-docs`, with its shared execution policy and verify-command guidance. Scope is only `docs/requirements/traceability.md`. Relevant source/receipts were read directly because deferred Serena tools are unavailable. Native search was confined to documentation/non-code evidence; no implementation, tests, manifests, OMA definitions or mission state were edited.

`git status --short` and `git rev-parse HEAD` inspected preceding changes and confirmed the accepted HEAD. The initial worktree had 119 staged Governor deliverables and no matrix. `av.yaml` reported Operation not permitted during status; it remains uninspected and no workaround was attempted. The first stdout-to-JSON fingerprint attempt failed because a Git diagnostic was mixed into the captured stream; a second lookup assumed /tmp although the platform uses a different temporary directory. A corrected cached-path-only snapshot retained all 119 hashes/index entries in local temporary storage; no repository file was changed by those failed bookkeeping attempts.

`oma docs verify --help` returned exit 0 and confirmed that verification always regenerates `docs/generated/doc-refs.json`. Running it would exceed the single-file assignment, so the automated drift scan/sync was not run. This report uses **manual reference inspection — `oma docs verify` did not run**. HTTP(S) URLs are not needed as acceptance evidence and no external URL scan is claimed. Source anchors, JSON pointers, non-ignored path visibility, inventory arithmetic, reciprocal mappings and unchanged preceding file/index bytes are checked without native gates. The first `bun scripts/requirements/traceability.ts` format check exited 1 with six Complete rows linking observations without an affirmative execution selector; all inventories and phase sums already reconciled. The document was corrected by linking the relevant actual passing case/command, and by downgrading two metric catalog claims whose exact cumulative/named projections were not established. No validator or test was edited. The final handoff reports the rerun and preservation-check outcomes; task-10 owns formal test execution.

### Task-9 check outcomes and acceptance handoff

The semantic pass also narrowed MET-001, MET-005 and MET-006 to Unverified: native daemon CPU percent, pressure injection and child identity do not themselves prove host CPU utilization, job peak-memory bytes or host available-memory bytes. Their evidence gaps are preserved. Governor task-9 primary totals were **316 = 19 Complete + 96 Partial + 26 Unverified + 175 Outstanding**, with zero Blocked. The supported Bun-script update above now reconciles **316 = 23 Complete + 94 Partial + 24 Unverified + 175 Outstanding**, with zero Blocked.

| Check performed | Command or inspection | Observed outcome |
| --- | --- | --- |
| Accepted baseline and diff intake | `git rev-parse HEAD`; `git status --short` | Exit 0; accepted HEAD matches; 119 preceding staged paths preserved. Status reported the actual av.yaml permission denial. |
| Documentation tool capability | `oma docs verify --help` | Exit 0; documented mandatory out-of-scope index write, so no verify/sync mutation was performed. |
| Source/inventory extraction | Read-only Python parsing of actual SRS declarations outside fences | Exit 0; 165 Requirements + 47 Acceptance + 104 Catalogs, plus all 30 toggle keys. |
| Corrected matrix validator | `bun scripts/requirements/traceability.ts` | Exit 0, valid=true; missing requirement/AT/catalog ID lists and duplicate list empty; all fields and all 18 phase summaries reconcile. This is a document-format CLI invocation, not the final two-file test run. |
| Manual local references | Read-only Markdown target/heading and JSON-pointer resolution, with `git check-ignore --no-index --stdin` visibility | Exit 0 for inspection; 568 links, 8 distinct non-ignored files, 356 Markdown anchors and 201 JSON selectors resolve. Git visibility itself returns expected exit 1 with no ignored paths. No HTTP(S) scan. |
| Mapping and assessment consistency | Read-only reciprocal Requirements/Acceptance mapping and Status/Assessment checks | Exit 0; reciprocal declared mappings and correct Pending split. Supplemental cases/toggles excluded from primary totals. |
| Preservation | SHA-256 plus exact Git index-entry comparison against task-entry snapshot | Exit 0; all 119 preceding worktree files and index entries match. Only this new document is staged by the Curator. |
| Whitespace/delivery | `git diff --cached --check -- docs/requirements/traceability.md`; explicit-path staging | Exit 0; document is non-ignored and its staged bytes match the delivered worktree file. |

Acceptance checklist for task-9:

- [x] Real non-ignored documentation file enumerates all 316 original primary IDs individually, without range rows, plus declared goals/toggles and source-only Governor clauses.
- [x] Every primary row has an actual source anchor, one primary phase, accurate status/evidence boundary and cycle; unsupported wider scope is retained.
- [x] Phase 0–5 and acceptance-family totals reconcile, with an explicit Pending split and non-overlapping cycle-delta explanation.
- [x] All linked evidence resolves; complete claims have affirmative execution selectors; historical-only and forthcoming final-gate results are not promoted.
- [x] Only the owned documentation file changes; no implementation/test/gate configuration or other Actor report is edited, and preceding work is preserved.

No task-9 documentation blocker remains. The remaining formal two-file execution, six final gates/coverage, affected desktop build/smoke, independent QA and Chief completion synthesis are downstream responsibilities. Interface compatibility is documentary only: task-5 DTOs, schema, command argv, parser vocabulary and all original acceptance criteria are consumed unchanged. This file is the sole material handoff; local temporary parsing/fingerprint helpers are not required reviewer artifacts.
