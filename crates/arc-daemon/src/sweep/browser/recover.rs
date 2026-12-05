//! The browser restart verifier (SRS 12.11, SWP-018, AT-SWP-10).
//!
//! Under the kind's pass lock, before any discovery: a row a crash left
//! CLAIMED or REVALIDATED never started deleting and is released for the
//! next pass; every row left DELETING is re-examined against its recorded
//! profile and artifact identities and the files now present. A replaced
//! target is recorded (`path changed`) and never deleted further; an
//! unchanged one (present or staged) is resumed; a removed one is verified.
use super::{
    delete::{fail, resume},
    pass::{blocking, now, Ctx, KIND},
    remove::{self, Place},
    store,
};
use crate::sweep::project::identity::Node;
use arc_ipc::sweep::{owned as reasons, RunResult, SweepKind};
use arc_storage::gc_ledger::{
    self as ledger, DeletingVerifier, Failure, LedgerRow, RecoveryVerdict,
};
use std::collections::HashMap;

/// Verdicts read before the writer step, keyed by ledger row id.
struct Verdicts(HashMap<String, RecoveryVerdict>);

impl DeletingVerifier for Verdicts {
    fn kind(&self) -> SweepKind {
        KIND
    }
    fn verify(&self, row: &LedgerRow) -> RecoveryVerdict {
        // A row that appeared after the verdicts were read is not deleted.
        self.0
            .get(&row.id)
            .cloned()
            .unwrap_or_else(|| RecoveryVerdict::Failed("NOT_VERIFIED".into()))
    }
}

/// The recorded profile and artifact nodes of one DELETING row.
fn nodes(c: &rusqlite::Connection, row: &LedgerRow) -> arc_storage::jobs::JobResult<Vec<Node>> {
    let recorded = row
        .canonical_path
        .as_deref()
        .zip(row.canonical_file_identity.as_deref())
        .and_then(|(path, file)| super::facts::node(path, file));
    let Some(profile) = recorded else {
        return Ok(Vec::new());
    };
    let mut nodes = vec![profile];
    if let Some(found) = store::profile(c, &row.resource_identity)? {
        nodes.extend(found.artifacts);
    }
    Ok(nodes)
}

/// The verdict of one row from the files now present.
pub(super) fn verdict(nodes: &[Node]) -> RecoveryVerdict {
    if nodes.is_empty() {
        return RecoveryVerdict::IdentityChanged;
    }
    let mut left = false;
    for node in nodes {
        match remove::place(node) {
            Place::Changed => return RecoveryVerdict::IdentityChanged,
            Place::Present | Place::Staged => left = true,
            Place::Gone => {}
        }
    }
    if left {
        RecoveryVerdict::Resume
    } else {
        // Removed before the restart; that amount was not measured.
        RecoveryVerdict::Deleted { reclaimed_bytes: 0 }
    }
}

/// Reconcile the browser rows a crash left in flight.
pub(super) async fn recover(ctx: &Ctx<'_>, result: &mut RunResult) -> Result<(), &'static str> {
    for id in ctx.store(|c| store::stranded(c)).await? {
        let reason = Failure::Protected("interrupted".into());
        fail(ctx, &id, reason, result).await?;
    }
    let rows = ctx
        .store(|c| {
            ledger::deleting_rows(c, KIND)?
                .into_iter()
                .map(|row| Ok((nodes(c, &row)?, row)))
                .collect::<arc_storage::jobs::JobResult<Vec<_>>>()
        })
        .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let (verdicts, rows) = blocking(move || {
        let verdicts: HashMap<_, _> = rows
            .iter()
            .map(|(nodes, row)| (row.id.clone(), verdict(nodes)))
            .collect();
        (verdicts, rows)
    })
    .await?;
    let report = ctx
        .store(move |c| ledger::recover(c, &Verdicts(verdicts), now()))
        .await?;
    result.deleted += report.verified.len() as u64;
    result.protected += report.protected.len() as u64;
    result.failed += report.failed.len() as u64;
    for row in report.resume {
        let nodes = rows
            .iter()
            .find(|(_, candidate)| candidate.id == row.id)
            .map(|(nodes, _)| nodes.clone())
            .unwrap_or_default();
        if nodes.is_empty() {
            let reason = Failure::Protected(reasons::PROTECTION_PATH_CHANGED.into());
            fail(ctx, &row.id, reason, result).await?;
        } else {
            resume(ctx, &row.id, nodes, result).await?;
        }
    }
    Ok(())
}
