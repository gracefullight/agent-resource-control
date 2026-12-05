//! The conversation restart verifier (SRS 12.11).
//!
//! Under the kind's pass lock, before any discovery: a row a crash left
//! CLAIMED or REVALIDATED never started deleting and is released for the
//! next pass (`interrupted`); every row left DELETING is re-examined against
//! the record identity it claimed. A replaced record is recorded
//! (`path changed`) and never deleted; an unchanged one is resumed through
//! the same gate and held-open re-check; a removed one is verified.
use super::{
    delete::{interrupted, resume},
    facts::{self, FileState},
    pass::{blocking, now, Ctx, KIND},
    store,
};
use crate::sweep::project::identity::Node;
use arc_ipc::sweep::{owned as reasons, RunResult, SweepKind};
use arc_storage::gc_ledger::{self as ledger, DeletingVerifier, LedgerRow, RecoveryVerdict};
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

/// The record node a DELETING row claimed.
fn claimed(row: &LedgerRow) -> Option<Node> {
    store::node(
        row.canonical_path.as_deref()?,
        row.canonical_file_identity.as_deref()?,
    )
}

/// The verdict of one row from the file now present.
pub(super) fn verdict(node: Option<&Node>) -> RecoveryVerdict {
    match node.map(facts::state) {
        None | Some(FileState::Changed) => RecoveryVerdict::IdentityChanged,
        Some(FileState::Same) => RecoveryVerdict::Resume,
        // Removed before the restart; that amount was not measured.
        Some(FileState::Gone) => RecoveryVerdict::Deleted { reclaimed_bytes: 0 },
    }
}

/// Reconcile the conversation rows a crash left in flight.
pub(super) async fn recover(ctx: &Ctx<'_>, result: &mut RunResult) -> Result<(), &'static str> {
    for id in ctx.store(|c| store::stranded(c)).await? {
        interrupted(ctx, &id, "interrupted", result).await?;
    }
    let rows = ctx.store(|c| ledger::deleting_rows(c, KIND)).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let (verdicts, rows) = blocking(move || {
        let verdicts: HashMap<_, _> = rows
            .iter()
            .map(|row| (row.id.clone(), verdict(claimed(row).as_ref())))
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
        let node = rows
            .iter()
            .find(|candidate| candidate.id == row.id)
            .and_then(claimed);
        match node {
            Some(node) => resume(ctx, &row.id, node, result).await?,
            None => {
                interrupted(ctx, &row.id, reasons::PROTECTION_PATH_CHANGED, result).await?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::MetadataExt};

    #[test]
    fn a_kept_record_resumes_a_removed_one_verifies_and_a_replaced_one_stops() {
        let dir = std::env::temp_dir().join(format!("arc-conv-recover-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dir = fs::canonicalize(&dir).unwrap();
        let file = dir.join("s.jsonl");
        fs::write(&file, b"{}\n").unwrap();
        let m = fs::metadata(&file).unwrap();
        let node = Node {
            path: super::super::locate::identity_path(m.dev(), m.ino()),
            device: m.dev(),
            inode: m.ino(),
        };
        assert_eq!(verdict(Some(&node)), RecoveryVerdict::Resume);
        assert_eq!(verdict(None), RecoveryVerdict::IdentityChanged);
        fs::remove_file(&file).unwrap();
        assert_eq!(
            verdict(Some(&node)),
            RecoveryVerdict::Deleted { reclaimed_bytes: 0 }
        );
        // A record replaced at the claimed name is another file: a node
        // addressed by that name is never resumed.
        fs::write(&file, b"{}\n").unwrap();
        let named = Node {
            path: file.to_str().unwrap().into(),
            ..node.clone()
        };
        assert_eq!(verdict(Some(&named)), RecoveryVerdict::IdentityChanged);
        let _ = fs::remove_dir_all(&dir);
    }
}
