//! The destructive half for one eligible conversation record (SRS 12.8,
//! 12.11): ELIGIBLE -> CLAIMED -> fresh facts ([`super::facts`]) and the
//! frozen safety validator ([`crate::sweep::safety::validate`]) on current
//! state -> REVALIDATED (`outcomes::revalidation`) -> DELETING
//! (`Point::ConversationDelete`) -> a last held-open and identity re-check
//! immediately before the effect -> the one standalone file unlinked
//! through its identity path ([`super::locate`]) ->
//! VERIFIED with the measured before/after allocated bytes
//! (`outcomes::reclaimed`), or FAILED with its protection or error.
//!
//! Only the record file itself is removed: no archive, export, summary or
//! copy is written, nothing is read beyond the format head, and no network
//! is touched. Nothing here offers or records an undo.
use super::{
    facts::{self, FileState},
    locate,
    pass::{blocking, now, Ctx, KIND},
    store,
};
use crate::sweep::{
    internal_limits,
    owned::{self, OwnedGate},
    project::{identity::Node, inactivity::ProcessActivity},
    safety::{self, Outcome, Subject},
    start_guard::{self, Point},
};
use arc_ipc::sweep::{owned as reasons, RunResult};
use arc_storage::gc_ledger::{
    self as ledger,
    outcomes::{self, Measured},
    Claim, LedgerRow,
};
use std::path::Path;

/// How one attempt ends before the effect.
enum Stop {
    Protected(&'static str),
    Failed(&'static str),
}

async fn stop(
    ctx: &Ctx<'_>,
    id: &str,
    stop: Stop,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    let id = id.to_owned();
    match stop {
        Stop::Protected(reason) => {
            result.protected += 1;
            ctx.store(move |c| outcomes::skipped_protected(c, &id, reason, now()).map(|_| ()))
                .await
        }
        Stop::Failed(code) => {
            result.failed += 1;
            ctx.store(move |c| outcomes::failed(c, &id, code, None, now()).map(|_| ()))
                .await
        }
    }
}

/// Fresh facts and the safety validator on current state.
async fn revalidate(ctx: &Ctx<'_>, row: LedgerRow) -> Result<Result<Node, Stop>, &'static str> {
    let id = row.id.clone();
    let record = ctx
        .store(move |c| match store::resource_of(c, &id)? {
            Some(resource) => store::record(c, &resource),
            None => Ok(None),
        })
        .await?;
    blocking(move || {
        let Some(record) = record else {
            return Err(Stop::Protected(reasons::PROTECTION_PATH_CHANGED));
        };
        // Open files and working directories are read by the validator
        // below and again immediately before the effect ([`unlink`]).
        let (now_ms, ttl) = (
            crate::sweep::cadence_now_ms(),
            internal_limits::current().conversation_ttl_ms,
        );
        let decided = facts::decide(&record, &ProcessActivity::default(), now_ms, ttl);
        if let Some(reason) = decided.protection {
            return Err(Stop::Protected(reason));
        }
        // Identity through the identity path; holders against the path the
        // kernel reports, read in memory only.
        let Some(current) = decided.current else {
            return Err(Stop::Protected(reasons::PROTECTION_PATH_CHANGED));
        };
        let by_identity = Path::new(&record.node.path).to_path_buf();
        let read = || facts::identity(&by_identity);
        let subject = Subject {
            kind: KIND,
            row: &row,
            path: Some(&current),
            read_identity: &read,
        };
        match safety::validate(&subject) {
            Outcome::Proceed => Ok(record.node),
            Outcome::Protected(reason) => Err(Stop::Protected(reason)),
            Outcome::Failed(code) => Err(Stop::Failed(code)),
        }
    })
    .await
}

/// Claim, revalidate and delete one ELIGIBLE row.
pub(super) async fn delete(
    ctx: &Ctx<'_>,
    id: &str,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    let claim_id = id.to_owned();
    let claimed = ctx
        .store(move |c| {
            if owned::gate(c, KIND)? != OwnedGate::Allowed {
                return Ok(None);
            }
            match ledger::claim(c, &claim_id, now())? {
                Claim::Claimed => ledger::get(c, &claim_id),
                _ => Ok(None),
            }
        })
        .await?;
    let Some(row) = claimed else {
        return Ok(());
    };
    let attempt = row.attempt_count.saturating_add(1);
    let node = match revalidate(ctx, row).await? {
        Ok(node) => node,
        Err(reason) => return stop(ctx, id, reason, result).await,
    };
    let start_id = id.to_owned();
    let started = ctx
        .store(move |c| {
            start_guard::load(c);
            let at = now();
            if let OwnedGate::RecordOnly(reason) | OwnedGate::Closed(reason) = owned::gate(c, KIND)?
            {
                return Ok(Err(Some(reason)));
            }
            if !outcomes::revalidation(c, &start_id, attempt, at)? {
                return Ok(Err(None));
            }
            Ok(match ledger::deleting(c, &start_id, at)? {
                Claim::Claimed => Ok(()),
                Claim::Gated(_) => Err(Some("sweeper off")),
                Claim::Lost => Err(None),
            })
        })
        .await?;
    match started {
        Ok(()) => purge(ctx, id, node, result).await,
        Err(None) => Ok(()),
        Err(Some(reason)) => stop(ctx, id, Stop::Protected(reason), result).await,
    }
}

/// The effect's outcome.
enum Effect {
    Removed(Measured),
    Protected(&'static str),
    Failed(&'static str),
}

/// Re-check, then unlink the one file and measure it.
fn unlink(node: &Node) -> Effect {
    let path = Path::new(&node.path);
    match facts::state(node) {
        FileState::Same => {}
        // Gone or replaced by someone else: nothing of ours to delete.
        FileState::Gone | FileState::Changed => {
            return Effect::Protected(reasons::PROTECTION_PATH_CHANGED)
        }
    }
    let Some(current) = locate::resolve(node) else {
        return Effect::Protected(reasons::PROTECTION_PATH_CHANGED);
    };
    // Held open: read again immediately before the effect.
    if ProcessActivity::capture().open_inside(&current) {
        return Effect::Protected(reasons::PROTECTION_OPEN_FILE);
    }
    let before = facts::allocated(path);
    if std::fs::remove_file(path).is_err() {
        return Effect::Failed("DELETE_FAILED");
    }
    let after = match facts::state(node) {
        FileState::Gone => 0,
        _ => facts::allocated(path),
    };
    Effect::Removed(Measured {
        before_allocated: before,
        after_allocated: after,
    })
}

/// DELETING -> unlink -> VERIFIED or FAILED. Waits at
/// `Point::ConversationDelete` first (the start barrier).
pub(super) async fn purge(
    ctx: &Ctx<'_>,
    id: &str,
    node: Node,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    if start_guard::wait(Point::ConversationDelete).await.is_err() {
        return stop(ctx, id, Stop::Failed("START_BARRIER_FAILED"), result).await;
    }
    let effect = blocking(move || unlink(&node)).await?;
    let id = id.to_owned();
    match effect {
        Effect::Removed(measured) => {
            result.deleted += 1;
            result.reclaimed_bytes = result.reclaimed_bytes.saturating_add(measured.reclaimed());
            ctx.store(move |c| outcomes::reclaimed(c, &id, measured, now()).map(|_| ()))
                .await
        }
        Effect::Protected(reason) => stop(ctx, &id, Stop::Protected(reason), result).await,
        Effect::Failed(code) => stop(ctx, &id, Stop::Failed(code), result).await,
    }
}

/// Continue a row a crash left DELETING whose file kept its identity.
pub(super) async fn resume(
    ctx: &Ctx<'_>,
    id: &str,
    node: Node,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    let gate = ctx
        .store(|c| {
            start_guard::load(c);
            owned::gate(c, KIND)
        })
        .await?;
    match gate {
        OwnedGate::Allowed => purge(ctx, id, node, result).await,
        OwnedGate::RecordOnly(reason) | OwnedGate::Closed(reason) => {
            stop(ctx, id, Stop::Protected(reason), result).await
        }
    }
}

/// `Stop::Protected` for the restart verifier.
pub(super) async fn interrupted(
    ctx: &Ctx<'_>,
    id: &str,
    reason: &'static str,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    stop(ctx, id, Stop::Protected(reason), result).await
}
