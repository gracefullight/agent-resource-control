//! The project verifier of DELETING ledger rows after a restart (SRS
//! 12.11, SWP-018): read off the writer, then applied by
//! `arc_storage::gc_ledger::recover`. A row whose root or any member no
//! longer has its recorded identity is never deleted.
use super::{
    identity::{GroupIdentity, NodeState},
    remove,
};
use arc_ipc::sweep::SweepKind;
use arc_storage::gc_ledger::{DeletingVerifier, LedgerRow, RecoveryVerdict};
use std::collections::HashMap;

/// Verdicts computed before the writer job, keyed by ledger row id.
pub(crate) struct Verdicts(HashMap<String, RecoveryVerdict>);

impl DeletingVerifier for Verdicts {
    fn kind(&self) -> SweepKind {
        SweepKind::Project
    }
    fn verify(&self, row: &LedgerRow) -> RecoveryVerdict {
        // A row that appeared after the verdicts were read is not deleted.
        self.0
            .get(&row.id)
            .cloned()
            .unwrap_or_else(|| RecoveryVerdict::Failed("NOT_VERIFIED".into()))
    }
}

/// The verdict for one row from the filesystem now.
pub(crate) fn verdict(row: &LedgerRow) -> RecoveryVerdict {
    let Some(identity) = row
        .canonical_file_identity
        .as_deref()
        .and_then(GroupIdentity::decode)
    else {
        return RecoveryVerdict::IdentityChanged;
    };
    if identity.root.state() != NodeState::Same {
        return RecoveryVerdict::IdentityChanged;
    }
    let mut present = false;
    for member in &identity.members {
        if member.device != identity.root.device {
            return RecoveryVerdict::IdentityChanged;
        }
        match remove::pending(&identity.root, member) {
            Ok(false) => {}
            Ok(true) => return RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into()),
            Err(_) => return RecoveryVerdict::Failed("STAGING_UNVERIFIED".into()),
        }
        match member.state() {
            NodeState::Same => present = true,
            NodeState::Gone => {}
            NodeState::Changed => return RecoveryVerdict::IdentityChanged,
        }
    }
    if present {
        RecoveryVerdict::Resume
    } else {
        // Removed before the restart; the amount freed then was not
        // measured, so none is claimed.
        RecoveryVerdict::Deleted { reclaimed_bytes: 0 }
    }
}

pub(crate) fn verdicts(rows: &[LedgerRow]) -> Verdicts {
    Verdicts(
        rows.iter()
            .map(|row| (row.id.clone(), verdict(row)))
            .collect(),
    )
}
