# Phase 3 headless Sweeper QA (oma-qa)

## Reviewed snapshot

Commit `0b72be1ad37135cbf0c0665cbf0490aa82e1cd99`, tree
`23d5613cf9c534ef3ee7d2b6aa02eb9716b325a3`, parent baseline `e9f3fd5e`
(tree `b8890be1`). This checkout's HEAD; the `refs/agent-valley/...` names do
not resolve here. 69 files, +11,672/-907. At review time the mission
worktree (runner cwd) matched it in `crates/`, `docs/`, `.arc-verify/` and
root manifests (15 untracked files byte-identical). Every changed path has a
contract owner; largest changed file 482 lines. No `docs/` change: SAFE-013,
MET-018, MET-020 Pending and NFR-018 Partial (Remaining 3-4); rows are
Integration's. Evidence: source, lane reports, runner receipts. QA ran no
gate or GUI.

## Production-path coverage

**NFR-018 item 3 and MET-018 item 1**: arc-cli / `sweep_headless` /
`journey::headless_sweeper_journey_and_candidate_count`. Built `arcctl`,
build-identity-checked daemon (`fixtures/sweep_daemon.rs:25-71`), offline
docker stub, logging git shim. Exact figures: first `sweep scan` (4,1)/(6,1),
`sweep run --scan-only` (3,1)/(4,1) (`journey.rs:205-248`). Exact 7-member
identity set, `gc.candidates.count`=7 = sum of scan candidates, unchanged at
`--limit 2` (`:262-323`). Zero-effect checks each have a positive control:
delete-starts 0 then 5 (`:213,:410`), exact destructive calls (`:408`),
`app/target` removed (`:396`), git calls >0 per repo (`:192,:244`) and
unchanged by inventory reads (`:332`). Seeded DELETING row unchanged by
previews (`:250,:391`), scan-only switch unchanged (`:371`), no cadence tick
(`:425`). Seeded VERIFIED row, vanished container and post-run history are
excluded (`:219-248,:413-424`). Both aliases are routed; `run --scan-only
--now` routes to `sweep.scan` (`seam.rs:135-137`). Older daemon:
`SWEEP_UNSUPPORTED`, no `sweep.run` (`older_peer.rs:122-169`). The named
test reads and pauses switches only; CLI `switch set` gates are in
`coherence::a_closed_switch_skips_the_docker_preview_before_any_engine_call`
(same binary, with an engine-call control).

**SAFE-013 items 1-2 (Project/Docker)**: arc-daemon / `sweep_global_off` /
`global_off_blocks_project_and_docker_starts`. Switch committed and read
back through the daemon (`lab.rs:193-211`). Barrier reached is asserted
before OFF (`sweep_global_off.rs:192,207`). Effect checks: file bytes,
volume file, exact destructive log, completed-delete audit (`:165-178`).
Trials: resumed Project+Docker (`:271-274`), resumed prune (`:293-296`),
fresh Project staged then restored (`:300-304`), Docker delete (`:308`),
prune (`:316-322`), OFF before a pass (`:217-218`). ON progress at
`:276-283,:327-335`. The guard is taken at `remove.rs:206`,
`docker/exec.rs:141` and the Governor commit (`execution.rs:52-62`).

**SAFE-013 (Reaper)**: arc-daemon / `managed_exec` /
`reaper_global_off::global_off_blocks_reaper_signals_and_pending_escalation`.
Real `arcctl exec` wrapper around a child that logs SIGTERM. A daemon frame
log is written under the permit (`executor.rs:77-90`). OFF before a pass
(`:293-301`) and at the claim barrier (`:305-315`), for TERM and the pending
KILL (`:357-375`). The logs, child liveness and absent outcome stay
unchanged. ON gives TERM, then KILL and confirmation (`:318-334,:378-390`).

**MET-020 item 1**: arc-daemon / `managed_exec` /
`reaper_metric::confirmed_orphan_termination_metric_survives_restart`.
Built `arcctl sweep metrics --json` with an exact one-key object. 0
baseline (`:205`). Protected BLOCKED/PROTECTED adds 0 (`:210-213,:266-279`).
An accepted signal with no outcome reads 0, also after a grace pass
(`:216-226`). A recorded but unconfirmed exit reads 0 (`:229-238`).
Confirmation gives +1 (`:240-246`), kept over repeat passes and a restart
(`:249-256`). A failed read is `SWEEP_UNAVAILABLE`, not 0 (`:282-293`). The
query counts distinct RECLAIMED/TERMINATION_CONFIRMED (`metric.rs:18-33`).
The confirmed exit is a voluntary code-17 exit after an accepted SIGTERM.
Protection uses the existing SQL convention (`reaper_safety.rs:98`).

Assertion audit: no tautological count, no permissive membership check, no
zero-case selection and no invented outcome. Every zero assertion follows
an observed barrier or has a nonzero control.

## Findings

No blocker for any lane owner. Earlier findings are resolved in source:
- headless: Git lookup (`pipeline.rs:236-240`), root removal
  (`scan.rs:107-123`), closed switch (`docker.rs:201`), discovery shim
  (`journey.rs:291-337`);
- global-off: purge permit (`remove.rs:203-211`), split resumed trials,
  two-ended Reaper count, the start-guard tests use no sleep;
- metric: timing note (`reaper_metric.rs:12-16`).
Gaps named in plan reviews are covered as shown above.

1. MEDIUM, follow-up, owner `sweeper-headless` (L1). The inventory is
   stale after a permitted sweep. A Sweep pass publishes the frozen
   observation before deleting (`pipeline.rs:294`, then `:323`;
   `docker/pass.rs:258`, then deletes). `observation::members` reads only
   the TEMP projection (`observation.rs:280-314`), and nothing on the delete
   path writes it (only `observation.rs:154` and `project_roots.rs:200`).
   Traced in source, not executed: `inventory` straight after `run --now`
   would still list `~/work/app/target` as ELIGIBLE and count it. The
   journey reads inventory only after a rescan (`journey.rs:394-416`). This
   matches the contract and does not falsify MET-018 1 or NFR-018 3. Fix:
   republish after deletes, or filter members by live ledger state; then
   assert inventory=4 right after `run --now`.
2. LOW, follow-up, `sweeper-safety`. `start_guard::begin` waits on a std
   Condvar (`start_guard.rs:70-78`) from async `executor.rs:77`, on the
   2-worker runtime (`main.rs:42`), while a commit is pending. The wait is
   bounded by one outstanding effect. Fix: take the permit in
   `spawn_blocking`, or use an async notify.
3. LOW, follow-up, `sweeper-safety`. The release daemon reads
   `ARC_SWEEP_START_BARRIER` (`start_guard.rs:238-262`). If it is set, each
   destructive start waits 60 s and is then refused. Fix: gate it like the
   Reaper fixture seams.
4. LOW, Integration. `contract.md` still says the permit covers only the
   "first Project rename". It omits the purge unlink and the Reaper
   `emitted` log. Integration can cite the coherence test as switch-set
   support for NFR-018 3.
Carried follow-ups: GIT_LOOKUP_FAILED constant; `members` walks unrelated
scopes before the limit; `sweep_project` binary 14.5 s.

## Runner evidence

Available from `target/av-runner/gates`, mission worktree:
- `cargo test -p arc-daemon --no-fail-fast`: 2026-12-02T02:22:40Z, 725 s,
  exit 0, input `b437b1d3…` unchanged. `sweep_global_off` 2/2 in 7.08 s;
  `managed_exec` 193/193 in 103.38 s with both named Reaper tests and the
  seams; daemon unit tests 284/284.
- `cargo test -p arc-cli --test sweep_headless`: 02:34:47Z, exit 0, 6/6 in
  6.11 s.
- New binaries are under 15 s. Reaper additions to `managed_exec`: lanes
  report 1.3-1.8 s alone and a 0.34 s lock hold; no offset.
- `*.flaky.json` `failedRuns: []`: no full-run/isolated case to record.

Pending (runner and Integration): `cargo fmt`; workspace clippy;
`cargo test --workspace --no-fail-fast` (`sweep_project*`/`sweep_docker*`
use the changed fixture; `arc-ipc` and `arc-storage` have only lane
reports); the 22-file `bun test` (latest receipt 2026-12-01T19:20Z predates
the lanes); 80% per-crate coverage; traceability; 500-line harness;
1,200 s budget. The rows stay open until then.
