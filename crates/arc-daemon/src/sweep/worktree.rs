//! Lane A: the Worktree Janitor as the `worktree` sweep kind (SRS 12.9),
//! wired by the owned-resources contract into `sweep.scan`,
//! `sweep.inventory`, `sweep.history` (ledger kind `worktree`), `sweep.run`,
//! `sweep.metrics` and the cadence.
//!
//! - Ownership: a Worktree is PROVEN only by its managed birth (`git
//!   worktree add` run by a tracked session through `arcctl exec`,
//!   `hook-exec`, the installed hook or `arcctl launch`; recorded in
//!   `resource_births` with its canonical path and `device:inode`). Every
//!   other listed worktree is protected `ownership_unverified`; the main
//!   worktree is protected `main worktree` under every switch state.
//! - Discovery: `git worktree list --porcelain -z` through the configured
//!   `ARC_GIT_PATH` ([`git`]), for each repository an agent-born Worktree
//!   belongs to. Without it the scope is `unavailable` (`git not
//!   configured`) and nothing is touched.
//! - Eligibility ([`pass::protection`]): the owner session ended (no running
//!   managed job holds its lease), 7+ days since the newest tree mtime and
//!   Git activity on the sweep clock (`ARC_SWEEP_CLOCK_SHIFT_FILE`), no
//!   process cwd or open file inside, no other lease, not locked, the same
//!   canonical identity. Dirty and untracked files are counted only.
//! - Removal ([`remove`]): the ledger's CLAIMED -> REVALIDATED -> DELETING
//!   -> VERIFIED/FAILED with `gc.*` audit rows, the `worktree-delete` start
//!   barrier and a Governor start permit, one `git worktree remove --force`,
//!   the measured reclaimed allocated bytes. [`remove::recover`] is the
//!   restart verifier.
//! - Gate: [`super::owned::gate`]. `sweeper.scan_only` or
//!   `sweeper.worktrees` OFF records candidates and their measured size and
//!   deletes nothing.
//! - Cadence: the first tick runs the restart verifier only; a full pass is
//!   due ten minutes later on the sweep clock, then every 24 h.
use crate::db_worker::DbClient;
use arc_ipc::sweep::{inventory::ScanResult, RunResult, SweepKind};
use arc_storage::jobs::JobResult;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

mod facts;
mod git;
mod pass;
mod remove;
mod store;
#[cfg(test)]
mod tests;

const KIND: SweepKind = SweepKind::Worktree;
/// One pass at a time; the cadence skips a tick while one runs.
static PASS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// The sweep-clock time the next scheduled pass is due.
static NEXT_PASS_AT_MS: AtomicU64 = AtomicU64::new(u64::MAX);
const FIRST_PASS_DELAY_MS: u64 = 10 * 60 * 1000;
const PERIOD_MS: u64 = 24 * 60 * 60 * 1000;
const PASS_BUDGET: Duration = Duration::from_secs(600);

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
    let attempt = pass::pass(client, deadline, false, Mode::Scan).await?.1;
    let id = KIND.as_str();
    let scoped = vec![Scoped {
        scope_id: id.into(),
        label: id.into(),
        attempt,
    }];
    super::scan::finish(client, KIND, scoped, deadline).await
}

/// `arcctl sweep run --now --kind worktree`.
pub(crate) async fn run_now(
    client: &DbClient,
    deadline: Instant,
) -> Result<RunResult, &'static str> {
    let _pass = PASS.lock().await;
    if !scoped(client, deadline).await? {
        return super::owned::no_scope_run(client, KIND, deadline).await;
    }
    super::summary::around(client, KIND, false, async {
        pass::pass(client, deadline, false, super::scan::Mode::Sweep)
            .await
            .map(|(result, _)| result)
    })
    .await
}

/// What a cadence tick starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tick {
    Recover,
    Pass,
    Idle,
}

fn tick(next: &AtomicU64, first: bool, now_ms: u64) -> Tick {
    if first {
        next.store(
            now_ms.saturating_add(FIRST_PASS_DELAY_MS),
            Ordering::Release,
        );
        return Tick::Recover;
    }
    if now_ms < next.load(Ordering::Acquire) {
        return Tick::Idle;
    }
    next.store(now_ms.saturating_add(PERIOD_MS), Ordering::Release);
    Tick::Pass
}

/// One tick of the sweep cadence; `first` runs the restart verifier.
pub(crate) async fn cadence(client: &DbClient, first: bool) {
    let work = tick(&NEXT_PASS_AT_MS, first, super::cadence_now_ms());
    if work == Tick::Idle {
        return;
    }
    let client = client.clone();
    tokio::spawn(async move {
        let Ok(_pass) = PASS.try_lock() else {
            return;
        };
        let deadline = Instant::now() + PASS_BUDGET;
        let outcome = match work {
            Tick::Pass => super::summary::around(&client, KIND, true, async {
                pass::pass(&client, deadline, true, super::scan::Mode::Sweep)
                    .await
                    .map(|(result, _)| result)
            })
            .await
            .map(|_| ()),
            _ => recover_only(&client, deadline).await,
        };
        if outcome.is_err() && work == Tick::Pass {
            NEXT_PASS_AT_MS.store(0, Ordering::Release);
        }
    });
}

async fn recover_only(client: &DbClient, deadline: Instant) -> Result<(), &'static str> {
    let Some(git) = git::Git::from_env() else {
        return Ok(());
    };
    let ctx = pass::Ctx {
        client,
        git,
        deadline,
        background: true,
    };
    remove::recover(&ctx, &mut RunResult::default()).await
}

/// Whether the kind's one scope exists (shown by `sweep.inventory`).
pub(crate) fn has_scope(connection: &rusqlite::Connection) -> JobResult<bool> {
    store::has_scope(connection)
}

/// `worktree.disk.footprint_bytes` (MET-011): measured allocated bytes.
pub(crate) fn footprint_bytes(connection: &rusqlite::Connection) -> JobResult<u64> {
    store::footprint_bytes(connection)
}

/// `gc.worktree.removed` (MET-021): Worktrees reclaimed and verified.
pub(crate) fn removed(connection: &rusqlite::Connection) -> JobResult<u64> {
    store::removed(connection)
}
