//! Lane B: the Agent-Owned Browser Reaper as the `browser` sweep kind (SRS
//! 12.7). Lane-owned entry module, wired by the owned-resources contract
//! into `sweep.scan`, `sweep.inventory`, `sweep.history` (ledger kind
//! `browser`), `sweep.run`, `sweep.metrics` and the cadence.
//!
//! - Ownership: a profile is a candidate only through a PROVEN managed
//!   birth whose command carried `--user-data-dir` and created the directory
//!   (`exec/births/browser.rs`); a reused directory adds only its session's
//!   lease. Personal Chrome, Edge and Firefox roots under `HOME` are listed
//!   as protected `personal browser profile` and never agent-owned.
//! - Deletion ([`delete`]): owner sessions ended and no other live lease, no
//!   live browser lock (a `SingletonLock` naming a dead PID is settled by
//!   the identity and holder re-check, never by the lock alone), no file,
//!   cwd or mapping held by a live process. An orphan browser (a verified
//!   managed child of an ended session holding the lock) is terminated only
//!   through `crate::reaper::terminate::request`; the profile is re-checked
//!   afterwards. The whole profile and the session's artifact directories
//!   (traces, videos, HAR) are removed and verified, and the measured bytes
//!   recorded.
//! - Gates ([`super::owned::gate`]): Governor or `sweeper.enabled` OFF skip
//!   the scope; `sweeper.scan_only` records candidates only;
//!   `sweeper.browsers` OFF records them protected `sweeper.browsers off`.
//!   The destructive start re-reads the gate and takes `start_guard`.
//! - Restart ([`recover`]): every `sweep.run` and the first cadence tick
//!   reconcile the rows a crash left in flight. The scheduled pass then runs
//!   every 24 h on the sweep cadence clock.
//! - Leases ([`leases`], SWP-024, NFR-021): births of several sessions (of
//!   any vendor) of one profile are one candidate with one lease per owner.
//!   The first cadence tick after a (re)start and every pass re-read each
//!   ACTIVE lease's holder by OS PID and start time and release (and audit)
//!   a dead holder's lease; a profile is eligible only once every lease is
//!   released.
use crate::db_worker::DbClient;
use arc_ipc::sweep::{inventory::ScanResult, RunResult};
use arc_storage::jobs::JobResult;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

mod delete;
mod facts;
mod leases;
mod pass;
mod recover;
mod remove;
mod store;

use pass::{Ctx, KIND};

/// One browser pass at a time (scheduled, `run --now` or `scan`).
static PASS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// The next due scheduled pass, in cadence ms; 0 before the first tick.
static NEXT_PASS_AT_MS: AtomicU64 = AtomicU64::new(0);
const PERIOD_MS: u64 = 24 * 60 * 60 * 1000;
const PASS_BUDGET: Duration = Duration::from_secs(1800);

/// `sweep.scan` of this kind: discovery and recording only.
pub(crate) async fn scan(client: &DbClient, deadline: Instant) -> Result<ScanResult, &'static str> {
    use super::scan::{Mode, Scoped};
    let _pass = PASS.lock().await;
    let ctx = Ctx {
        client,
        deadline,
        background: false,
    };
    let (_, attempt) = pass::pass(&ctx, Mode::Scan).await?;
    let scope = arc_ipc::sweep::owned::scope_id(KIND).unwrap_or_default();
    let scoped = vec![Scoped {
        scope_id: scope.into(),
        label: scope.into(),
        attempt,
    }];
    super::scan::finish(client, KIND, scoped, deadline).await
}

async fn sweep(
    client: &DbClient,
    deadline: Instant,
    background: bool,
) -> Result<RunResult, &'static str> {
    let _pass = PASS.lock().await;
    let ctx = Ctx {
        client,
        deadline,
        background,
    };
    super::summary::around(client, KIND, background, async {
        pass::pass(&ctx, super::scan::Mode::Sweep)
            .await
            .map(|(result, _)| result)
    })
    .await
}

/// `arcctl sweep run --now --kind browser`.
pub(crate) async fn run_now(
    client: &DbClient,
    deadline: Instant,
) -> Result<RunResult, &'static str> {
    sweep(client, deadline, false).await
}

/// One tick of the sweep cadence: the first runs the restart verifier, and
/// a full pass is due one period after it, then every period.
pub(crate) async fn cadence(client: &DbClient, first: bool) {
    let now_ms = super::cadence_now_ms();
    let client = client.clone();
    if first {
        NEXT_PASS_AT_MS.store(now_ms.saturating_add(PERIOD_MS), Ordering::Release);
        drop(tokio::spawn(async move {
            let _pass = PASS.lock().await;
            let ctx = Ctx {
                client: &client,
                deadline: Instant::now() + PASS_BUDGET,
                background: true,
            };
            let _ = recover::recover(&ctx, &mut RunResult::default()).await;
            // NFR-021: re-read every lease holder after the (re)start.
            let _ = leases::reconcile(&ctx).await;
        }));
        return;
    }
    if now_ms < NEXT_PASS_AT_MS.load(Ordering::Acquire) {
        return;
    }
    NEXT_PASS_AT_MS.store(now_ms.saturating_add(PERIOD_MS), Ordering::Release);
    drop(tokio::spawn(async move {
        if sweep(&client, Instant::now() + PASS_BUDGET, true)
            .await
            .is_err()
        {
            NEXT_PASS_AT_MS.store(0, Ordering::Release);
        }
    }));
}

/// Whether the kind's one scope exists: an agent profile birth or a
/// personal root to show as protected.
pub(crate) fn has_scope(connection: &rusqlite::Connection) -> JobResult<bool> {
    Ok(store::has_births(connection)?
        || !facts::personal_roots(facts::home().as_deref()).is_empty())
}

/// `browser.profile.footprint_bytes` (MET-012): agent-owned profiles only.
pub(crate) fn footprint_bytes(connection: &rusqlite::Connection) -> JobResult<u64> {
    store::footprint(connection)
}

/// `gc.browser.removed` (MET-022): profiles reclaimed and verified.
pub(crate) fn removed(connection: &rusqlite::Connection) -> JobResult<u64> {
    store::removed(connection)
}
