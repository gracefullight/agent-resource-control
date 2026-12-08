//! Lane B: Cache / Artifact GC with Disk Pressure as the `cache` sweep kind
//! (SRS 12.10, 12.11). Lane-owned entry module, dispatched by `sweep.scan`,
//! `sweep.inventory`, `sweep.history` (ledger kind `cache`), `sweep.run`
//! and the cadence.
//!
//! - Ownership: a tracked build run through `arcctl exec`, `hook-exec` or
//!   the installed hook records its working directory as a PROVEN
//!   `cache_scope` birth (`exec/births/cache.rs`). A directory under a scope
//!   is a candidate only when the project catalogue
//!   (`project::catalogue::classify`) names it *and* its creation time lies
//!   inside one recorded tracked run in that scope (registration to exit).
//!   Every other catalogue directory there is listed protected
//!   `ownership_unverified`; non-catalogue files are never read or touched.
//! - Eligibility ([`observe`]): no process with its cwd in the scope (`live
//!   build`), the project inactivity decision
//!   (`project::inactivity::{evaluate, decide}`) against
//!   [`super::internal_limits`]' `cache_inactivity_ms`, and no protected
//!   project data inside (`not rebuildable`). Dependency directories are
//!   shared dependency caches: recorded `SHARED` and protected
//!   `sweeper.shared_cache off` unless that switch is ON (default OFF).
//! - Removal ([`delete`]): ELIGIBLE -> CLAIMED -> the `cache-delete` start
//!   barrier -> [`super::safety::validate`] on current state -> REVALIDATED
//!   (`outcomes::revalidation`) -> DELETING -> `project::remove` (staged,
//!   then purged; no archive and no undo) -> VERIFIED with the measured
//!   before/after allocated bytes (`outcomes::reclaimed`). [`delete::recover`]
//!   is the restart verifier.
//! - Disk Pressure: with `sweeper.disk_pressure` ON and the free bytes of the
//!   volume below `disk_pressure_free_bytes`, a cadence tick starts a pass
//!   ahead of the schedule (at most one per ten minutes on the sweep clock,
//!   plus every tick after one stopped at a unit boundary until it
//!   completes) and eligible candidates are removed in the
//!   SWP-023 order ([`rank`]): rebuild cost, then use frequency. Otherwise
//!   the order is the creation order. The pass and each candidate it records
//!   carry the trigger `low disk` (never the threshold).
//! - Throttling (SWP-019): a cadence pass runs its filesystem work at
//!   `project::priority::Background` under the per-pass I/O budget
//!   (`pass_io_budget_entries`) and yields at its next unit boundary while a
//!   foreground Traffic job is QUEUED (`traffic_waiting::foreground_queued`).
//! - Incremental (R-020): a cache whose identity is unchanged, whose scope
//!   had no tracked run since its last walk and whose last walk is younger
//!   than a day reuses its `artifact_records` row instead of a walk.
//! - Gates ([`super::owned::gate`]): Governor or `sweeper.enabled` OFF skip
//!   the kind; `sweeper.scan_only` or `sweeper.cache` OFF record only.
//!
//! **Test seam.** `ARC_SWEEP_CACHE_TRACE_FILE` ([`trace`]): one JSON line per
//! cadence decision, pass, yield and budget stop. Unset in production.
use crate::db_worker::DbClient;
use arc_ipc::sweep::{inventory::ScanResult, RunResult, SweepKind};
use arc_storage::jobs::JobResult;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

mod delete;
mod observe;
mod pass;
mod rank;
mod store;
mod trace;

use pass::{Ctx, Trigger};

const KIND: SweepKind = SweepKind::Cache;
/// One cache pass at a time (scheduled, early, `run --now` or `scan`).
static PASS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// The next due scheduled pass on the cadence clock; 0 retries next tick.
static NEXT_PASS_AT_MS: AtomicU64 = AtomicU64::new(u64::MAX);
/// The earliest next Disk Pressure pass on the cadence clock; 0 at once.
static NEXT_EARLY_AT_MS: AtomicU64 = AtomicU64::new(0);
const PERIOD_MS: u64 = 24 * 60 * 60 * 1000;
/// Under Disk Pressure, one early pass per this period (and every tick
/// after a pass stopped at a unit boundary, until it completes).
const PRESSURE_PERIOD_MS: u64 = 10 * 60 * 1000;
const PASS_BUDGET: Duration = Duration::from_secs(1800);

async fn scoped(client: &DbClient, deadline: Instant) -> Result<bool, &'static str> {
    super::db(client, deadline, |c| store::has_scope(c))
        .await?
        .map_err(|error| error.code())
}

/// `sweep.scan` of this kind: discovery and recording only.
pub(crate) async fn scan(client: &DbClient, deadline: Instant) -> Result<ScanResult, &'static str> {
    use super::scan::{Mode, Scoped};
    let _pass = PASS.lock().await;
    if !scoped(client, deadline).await? {
        return Ok(super::owned::no_scope_scan());
    }
    let ctx = Ctx::new(client, deadline, false);
    let attempt = pass::pass(&ctx, Mode::Scan, Trigger::Run).await?.attempt;
    let scope = arc_ipc::sweep::owned::scope_id(KIND).unwrap_or_default();
    let scopes = vec![Scoped {
        scope_id: scope.into(),
        label: scope.into(),
        attempt,
    }];
    super::scan::finish(client, KIND, scopes, deadline).await
}

/// `arcctl sweep run --now --kind cache`.
pub(crate) async fn run_now(
    client: &DbClient,
    deadline: Instant,
) -> Result<RunResult, &'static str> {
    let _pass = PASS.lock().await;
    if !scoped(client, deadline).await? {
        return super::owned::no_scope_run(client, KIND, deadline).await;
    }
    let ctx = Ctx::new(client, deadline, false);
    super::summary::around(client, KIND, false, async {
        pass::pass(&ctx, super::scan::Mode::Sweep, Trigger::Run)
            .await
            .map(|done| done.result)
    })
    .await
}

/// One tick of the sweep cadence. The first runs the restart verifier and
/// schedules the first pass one period later; every later tick starts a
/// pass when one is due or, under Disk Pressure, ahead of the schedule.
pub(crate) async fn cadence(client: &DbClient, first: bool) {
    let now_ms = super::cadence_now_ms();
    let client = client.clone();
    if first {
        NEXT_PASS_AT_MS.store(now_ms.saturating_add(PERIOD_MS), Ordering::Release);
        drop(tokio::spawn(async move {
            let _pass = PASS.lock().await;
            let ctx = Ctx::new(&client, Instant::now() + PASS_BUDGET, true);
            let _ = delete::recover(&ctx, &mut RunResult::default()).await;
            trace::tick("recover");
        }));
        return;
    }
    drop(tokio::spawn(async move {
        let Ok(_pass) = PASS.try_lock() else {
            trace::tick("busy");
            return;
        };
        let ctx = Ctx::new(&client, Instant::now() + PASS_BUDGET, true);
        if !matches!(ctx.store(|c| store::has_scope(c)).await, Ok(true)) {
            // No tracked build yet: nothing to scan or record.
            trace::tick("idle");
            return;
        }
        let due = now_ms >= NEXT_PASS_AT_MS.load(Ordering::Acquire);
        let early = now_ms >= NEXT_EARLY_AT_MS.load(Ordering::Acquire);
        let pressure = if early || due {
            pass::pressure(&ctx).await
        } else {
            Ok(false)
        };
        let trigger = match pressure {
            Ok(true) if early => Trigger::LowDisk,
            Ok(_) if due => Trigger::Schedule,
            Ok(_) => {
                trace::tick("idle");
                return;
            }
            Err(_) => {
                trace::tick("unavailable");
                return;
            }
        };
        trace::tick(trigger.as_str());
        if due {
            NEXT_PASS_AT_MS.store(now_ms.saturating_add(PERIOD_MS), Ordering::Release);
        }
        let from = super::summary::start(&client, true).await;
        let finished = pass::pass(&ctx, super::scan::Mode::Sweep, trigger).await;
        if let Ok(done) = &finished {
            super::summary::finish(&client, KIND, from, &done.result, true).await;
        }
        let unfinished = finished.map_or(true, |done| done.stopped.is_some());
        let next_early = if unfinished {
            0
        } else {
            now_ms.saturating_add(PRESSURE_PERIOD_MS)
        };
        if trigger == Trigger::LowDisk {
            NEXT_EARLY_AT_MS.store(next_early, Ordering::Release);
        }
        if unfinished && trigger == Trigger::Schedule {
            // A failed, yielded or budget-stopped pass continues next tick.
            NEXT_PASS_AT_MS.store(0, Ordering::Release);
        }
    }));
}

/// Whether the kind's one scope exists: a tracked build's directory.
pub(crate) fn has_scope(connection: &rusqlite::Connection) -> JobResult<bool> {
    store::has_scope(connection)
}
