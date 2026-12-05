# Phase 3 headless Sweeper contract

Accepted tree `b8890be15bfcbd4aa38e5838248247e3337d5e6d`.

## File ownership

`crates/` paths. `d=arc-daemon`, `s=d/src/sweep`.

- Fixed: manifests/lockfiles, `arc-ipc/src/{lib,sweep}.rs` and
  `sweep/{inventory,inventory_tests,metrics}.rs`, `arc-cli/src/{main,sweep}.rs`,
  `d/src/{main,connection,sweep_dispatch}.rs`, `s/mod.rs`, `d/src/reaper/store.rs`,
  `arc-storage/src/{gc_ledger,reaper}.rs`, `d/build.rs`, `d/tests/support/*`,
  `d/tests/managed_exec.rs` and pressure/recovery fixtures,
  `arc-cli/tests/{fixtures/sweep_daemon,sweep_headless/seam}.rs`.
- L1 headless: `s/{scan,project,docker}.rs`,
  `s/project/{pipeline,scan,inactivity,catalogue,git,identity,priority}.rs`,
  `s/docker/{pass,pass/build_cache,inventory,plan,plan_tests,store,job_events}.rs`,
  `arc-storage/src/{gc_ledger/observation,project_roots}.rs` and `project_roots/*`,
  `arc-cli/src/sweep/scan.rs`, `arc-cli/tests/{sweep_headless*,sweep_project*,sweep_docker*}`
  except the fixed seam.
- L2 safety: `s/start_guard.rs`, `s/project/{destroy,authorization,remove*,recover}.rs`,
  `s/docker/{exec,pass/delete,pass/prune,pass/recover}.rs`, `d/src/reaper.rs`,
  `d/src/reaper/{executor,validate,evidence,registry,fixture}.rs`,
  `d/src/db_worker/governor/execution.rs`,
  `d/tests/{sweep_global_off*,fixtures/reaper_daemon.rs,managed_exec/reaper_{fixture,global_off}.rs}`.
- L3 metrics: `s/metrics.rs`, `arc-storage/src/reaper/metric.rs`,
  `arc-cli/src/sweep/metrics.rs`, `d/tests/managed_exec/reaper_metric.rs`.
- Integration: shared repairs, `docs/requirements/{closing,traceability}.md`.
  QA: `qa.md`.

## Shared interfaces

`sweep.scan {kind}`: owner mutation, adapters refused, 300 s.
`scan` and `run --scan-only [--now]` call it per kind, emitting
`{kind,result}` JSON lines. `sweep.inventory {kind?,limit?}`
(1–200, default 50) and `sweep.metrics {}` use the short writer timeout.
Unknown op gives `SWEEP_UNSUPPORTED` without fallback. Keep `sweep.v1`,
`RunRequest`, `sweep.run`, `--now` and legacy output.

Scan fields: `state,reason?,observed_at_ms?,scopes,omitted_scopes,repositories,
candidates,protected,estimated_bytes`. Figures sum new observations.
States: `observed`, `empty` (no Project roots), `skipped` (gate/pause),
`unavailable` (failed discovery), inventory-only `unscanned`. Docker
matches its sole scope's state/reason.

Scope key `(kind,scope_id)`: 32-hex registration ID or `docker`.
128 scopes by kind, ID; repeated labels allowed.
`omitted_scopes {count,candidates,protected,estimated_bytes}` sums the rest
(scan: new observations). `gc.candidates.count` totals before caps.
List `min(limit, displayed candidates)` entries by kind, ID, masked path,
resource type and ledger ID. Cap masked labels/paths at 256 UTF-8 bytes
(ellipsis, replace controls), other strings at 128. Validate totals,
references, 512 KiB bound.

Each pass publishes completed discovery with the candidate write before
deletes. `Scope::may_publish` checks active ID, path, inode/device.
Removal drops snapshots; replacement or restart starts unscanned (SQLite
TEMP). Skip/failure/incomplete retains; completed empty clears. Keep
`DISCOVERED`/protected and `ELIGIBLE` entries with sizes. Exclude history,
in-flight, backoff or exhausted rows. Inventory never scans.

`scan::Mode::Scan` takes the pass lock, honors `allows_scan` and
compatibility. Discovery, protection and eligibility writes only. No
recovery, claim, delete, prune or switch write.

`R<T>=Result<T,&'static str>`; async effects give `R<()>`;
closures/results are `Send+'static`.

- Project L1: `pipeline::blocking<T>(bool,impl FnOnce()->T)->R<T>`,
  `pipeline::gate_name(Gate)->Option<&'static str>`,
  `project::db_job<T>(&DbClient,Instant,bool,impl FnOnce(&mut Connection)->JobResult<T>)->R<T>`,
  `project::DELETE: tokio::sync::Mutex<()>`. L2:
  `destroy::delete_one(&DbClient,&str,&str,Instant,bool,&mut RunResult)`.
  `authorization::resume(&DbClient,GroupIdentity,Class,Instant,bool)->R<Outcome>`,
  `destroy::finish(&DbClient,&str,Outcome,Instant,bool,&mut RunResult)`,
  `recover::verdicts(&[LedgerRow])->Verdicts`.
- Docker L1: `pass::Ctx<'a>` with `executable:&'a Path`,
  `Ctx::store<T>(&self,impl FnOnce(&mut Connection)->JobResult<T>)->R<T>`,
  `now()->u64`, `gate_reason(Gate)->&'static str`. L2:
  `recover::recover(&Ctx,&mut RunResult)`,
  `delete::delete(&Ctx,&Facts,LedgerRow,bool,&mut RunResult)`,
  `delete::error(&str)->Failure`, `delete::fail(&Ctx,&str,Failure,&mut RunResult)`,
  `prune::claim(&Connection,&str,u64)->JobResult<(Option<String>,bool)>`,
  `prune::prune(&Ctx,&str,&mut RunResult)`.
- L2: `start_guard::begin()->Option<Permit>`, async `wait(Point)` and
  `wait_blocking(Point)` giving `io::Result<()>`. Governor Set holds the
  exclusive guard to commit/publish. Permit covers first Project
  rename and purge unlink, Docker spawn or Reaper request. Wait outside it.
  `Prepared::capture(GroupIdentity,Instant)` supplies inactivity
  facts, baseline. Stage in private same-volume ARC data,
  `/Users/Shared` or volume root (fixed ancestors), never OS
  temp/cache/trash; legacy anchors read-only. Sync vault before purge;
  restore exclusively. Validate manifest root/member/parent; keep unknown
  records. Leaf: sync `held.json` (path bytes, expected inode, parent,
  member), `RENAME_EXCL` to slot, sync `held.observed.json` (slot inode).
  Post-lookup, pre-effect: vault `payload` or record original path names
  the member; parent path = it+trail, else keep. Recheck watch after final
  lookup, before unlinking `held.keep`. Unlink only the watched inode;
  restore if vacant.
  Recovery keeps `payload`/`held*`. No guard, no detach.
  `ARC_SWEEP_START_BARRIER` sets the absolute fixture (Reaper: control)
  dir. Observe `<point>.reached`, create `<point>.release`.
  Points: `project`, `docker-delete`, `docker-prune`, `reaper-term`,
  `reaper-kill`. Unset is inert.
- L3: `reaper::confirmed_terminations(&Connection)->JobResult<u64>`
  counts distinct managed processes with `RECLAIMED/TERMINATION_CONFIRMED`.
  `sweep metrics --json` emits `{"gc.process.terminated":N}`. Writer errors
  propagate. No migration.

## HOST evidence

| Requirement | Crate / target / named test |
| --- | --- |
| NFR-018 1–2 | Accepted `.arc-verify/governor/integration.json#/task8/checks/cli-compatibility` and `#/nativeAcceptance/primarySequence` |
| NFR-018 3, MET-018 1 | arc-cli / sweep_headless / `headless_sweeper_journey_and_candidate_count` |
| SAFE-013 1–2 | arc-daemon / sweep_global_off / `global_off_blocks_project_and_docker_starts` |
| SAFE-013 1–2 | arc-daemon / managed_exec / `global_off_blocks_reaper_signals_and_pending_escalation` |
| MET-020 1 | arc-daemon / managed_exec / `confirmed_orphan_termination_metric_survives_restart` |

NFR-018 item 4 (Windows/WSL) is EXTERNAL.

## Runner checks

Once each: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace --no-fail-fast` and the fixed 22-file `bun test`.
Runner: prewarm, desktop, SwiftPM, 80%/crate coverage, traceability,
500-line, 1,200 s.

Prebuild `cargo build -p arc-daemon -p arc-cli --bins` in the test target;
identity hashes checkout root, input paths, bytes, mtimes. CLI sweep
fixtures: temp HOME and socket, durable fixture DB.
Daemon tests use `CARGO_BIN_EXE_*`, offline CLI builds. Clear env, set
temp HOME, PATH/config, forward LLVM_PROFILE_FILE, guard process groups and
EOF; watchdogs ≥60 s. Time prebuilt binaries (<15 s); offset growth.

Attempt 13: `remove` 42/42 2.80 s; 3 new RED on aa92a8f5 (moved payload,
hard-link write), GREEN after.
Seams 1.39/0.05/1.98 s.

First review lists all blockers. Reject unresolved findings, changed-line
defects or owned-file runner failures only. Record full-run failures that
pass alone; reject after two consecutive failures or one isolated failure.
QA writes once for its snapshot. Reject false statements, omitted earlier
production-path gaps or report path/size violations only.
