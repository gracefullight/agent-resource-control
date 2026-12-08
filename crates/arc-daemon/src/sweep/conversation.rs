//! Lane A: Conversation GC as the `conversation` sweep kind (SRS 12.8),
//! dispatched by `sweep.scan`, `sweep.inventory`, `sweep.history` (ledger
//! kind `conversation`), `sweep.run`, `sweep.metrics` and the cadence.
//!
//! - Ownership (PROVEN only): a record is a candidate only through a
//!   `conversation` birth that the installed vendor hook reported on the
//!   `hook-exec` route with the vendor, the session digest and the record
//!   path the hook payload documents (`exec/births/conversation.rs`).
//!   INFERRED and UNKNOWN records, and records in an unknown or changed
//!   format ([`format`]), are inventory only, recorded as protected skips.
//!   Path names are never evidence.
//! - Metadata only: `conversation_records` keeps the session digest, a
//!   `size:mtime:device:inode` fingerprint, the size, the last activity and
//!   the vendor format version. No conversation text is stored, logged or
//!   sent. `resource_objects` keeps only the record's identity path
//!   (`/.vol/<device>/<inode>`, [`locate`]), never its name, which for
//!   Claude Code is the raw session id; the display path shows only its
//!   masked directory.
//! - Deletion ([`delete`]): past the internal TTL
//!   ([`super::internal_limits`], ages on the sweep clock), no active or
//!   resumed session and no related agent process, no process holding the
//!   file open (re-checked immediately before the effect), a standalone file
//!   (never a database or a row inside one). The frozen validator
//!   ([`super::safety::validate`]) runs on current state, outcomes go only
//!   through `arc_storage::gc_ledger::outcomes`. Only the record file is
//!   unlinked: no archive, export, summary or network access, and no undo.
//! - Gates ([`super::owned::gate`]): Governor or `sweeper.enabled` OFF skip
//!   the scope; `sweeper.scan_only` records candidates only;
//!   `sweeper.conversations` OFF lists them protected
//!   `sweeper.conversations off`. The destructive start re-reads the gate
//!   and waits at `start_guard::Point::ConversationDelete`.
//! - Restart ([`recover`]): every `sweep.run` and the first cadence tick
//!   reconcile rows a crash left in flight; the scheduled pass then runs
//!   every 24 h on the sweep cadence clock and records one anonymous
//!   `sweep_completed` event (kind, count and size range only).
use crate::db_worker::DbClient;
use arc_ipc::sweep::{inventory::ScanResult, RunResult};
use arc_storage::jobs::JobResult;
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

mod delete;
mod facts;
mod format;
mod locate;
mod pass;
mod recover;
mod store;

use pass::{Ctx, KIND};

/// One conversation pass at a time (scheduled, `run --now` or `scan`).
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
    let outcome = {
        let _pass = PASS.lock().await;
        let ctx = Ctx {
            client,
            deadline,
            background,
        };
        super::summary::around(client, pass::KIND, background, async {
            pass::pass(&ctx, super::scan::Mode::Sweep)
                .await
                .map(|(result, _)| result)
        })
        .await
    };
    super::telemetry::record_outcome(client, KIND, background, outcome).await
}

/// `arcctl sweep run --now --kind conversation`.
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

/// Whether the kind's one scope exists: a hook-observed record birth.
pub(crate) fn has_scope(connection: &rusqlite::Connection) -> JobResult<bool> {
    store::has_births(connection)
}

/// `gc.conversation.removed` (MET-023): local chat records deleted and
/// verified, one per `gc.delete.completed` row of this kind.
pub(crate) fn removed(connection: &rusqlite::Connection) -> JobResult<u64> {
    store::removed(connection)
}
