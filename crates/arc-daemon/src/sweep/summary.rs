//! Switch-catalogue Lane C: the cleanup summary of each GC pass
//! (`notifications.cleanup`, SRS 15.4 L2120 "GC 성공: 조용히 Counter
//! 업데이트; 알림 ON인 경우 요약 표시", SRS 15.5 L2153).
//!
//! Every kind's destructive pass (`sweep.run` and the scheduled pass) reads
//! the audit [`start`] position while it holds its kind's pass lock, so two
//! passes of one kind never overlap, and calls [`finish`] with its result
//! before the lock is released. `arc_storage::cleanup_summary::record_pass`
//! derives the summary from the VERIFIED deletes the ledger recorded in
//! between and records it only while the switch is ON and the pass was not
//! scan-only. The `gc.*` counters are read from the same ledger rows, so
//! they update whatever the switch says. Recording is best effort: a busy
//! or failed writer never changes the pass result, and nothing here signals
//! or deletes anything.
use crate::db_worker::DbClient;
use arc_ipc::sweep::{RunResult, SweepKind};
use std::{
    future::Future,
    time::{Duration, Instant},
};

const BUDGET: Duration = Duration::from_secs(10);

async fn write<T: Send + 'static>(
    client: &DbClient,
    background: bool,
    work: impl FnOnce(&mut rusqlite::Connection) -> T + Send + 'static,
) -> Option<T> {
    let deadline = Instant::now() + BUDGET;
    if background {
        super::maintenance(client, deadline, work).await.ok()
    } else {
        super::db(client, deadline, work).await.ok()
    }
}

/// The audit position the pass starts after; `None` when it cannot be read
/// (the pass then records no summary).
pub(crate) async fn start(client: &DbClient, background: bool) -> Option<i64> {
    write(client, background, |c| {
        arc_storage::cleanup_summary::watermark(c).ok()
    })
    .await
    .flatten()
}

/// Record the summary of a finished `kind` pass that started at `from`.
pub(crate) async fn finish(
    client: &DbClient,
    kind: SweepKind,
    from: Option<i64>,
    result: &RunResult,
    background: bool,
) {
    let Some(from) = from else {
        return;
    };
    if result.deleted == 0 || result.scan_only {
        return;
    }
    let scan_only = result.scan_only;
    let now = crate::db_worker::jobs::now();
    let _ = write(client, background, move |c| {
        arc_storage::cleanup_summary::record_pass(c, kind, from, scan_only, now)
    })
    .await;
}

/// [`start`], the pass, then [`finish`] on its result. Call with the kind's
/// pass lock held.
pub(crate) async fn around(
    client: &DbClient,
    kind: SweepKind,
    background: bool,
    pass: impl Future<Output = Result<RunResult, &'static str>>,
) -> Result<RunResult, &'static str> {
    let from = start(client, background).await;
    let result = pass.await;
    if let Ok(run) = &result {
        finish(client, kind, from, run, background).await;
    }
    result
}
