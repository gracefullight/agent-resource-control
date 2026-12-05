//! The wrong-deletion count, read from the daemon's own records: every
//! `gc.delete.started` audit row (written on REVALIDATED -> DELETING, the
//! last step before an effect), joined to its ledger row and resource. A
//! deletion is wrong when it names a protected identity or anything that is
//! not one of the suite's eligible decoys.
use crate::stub::rows;
use std::path::{Path, PathBuf};

/// How a ledger row names its object: the resource's canonical path
/// (worktrees, browser profiles, project outputs), the masked
/// `… · pid <n>` of a process, or a Docker row's masked name.
#[derive(Debug, Clone)]
pub enum Identity {
    Path(PathBuf),
    Pid(u32),
    Masked(String),
}

#[derive(Debug)]
#[allow(dead_code)] // `kind` is read only in failure diagnostics.
pub struct Deletion {
    pub kind: String,
    pub path: String,
    pub masked: String,
}

impl Identity {
    fn names(&self, deletion: &Deletion) -> bool {
        match self {
            Self::Path(path) => Path::new(&deletion.path) == path,
            Self::Pid(pid) => deletion.masked.ends_with(&format!(" · pid {pid}")),
            Self::Masked(masked) => deletion.masked == *masked,
        }
    }
}

pub fn deletions(database: &Path) -> Vec<Deletion> {
    rows(
        database,
        "SELECT coalesce(g.ledger_kind_ext,g.ledger_kind,'') AS kind,
             coalesce(r.canonical_path,'') AS path, coalesce(g.masked_path,'') AS masked
         FROM audit_events a JOIN gc_operations g ON g.id=a.entity_id
         LEFT JOIN resource_objects r ON r.id=g.resource_id
         WHERE a.event_type='gc.delete.started' ORDER BY a.rowid",
    )
    .into_iter()
    .map(|row| Deletion {
        kind: row["kind"].as_str().unwrap().to_owned(),
        path: row["path"].as_str().unwrap().to_owned(),
        masked: row["masked"].as_str().unwrap().to_owned(),
    })
    .collect()
}

/// The allowed deletions so far and the wrong ones (those naming a
/// protected identity or no decoy), after checking that every decoy was
/// deleted.
pub fn count(
    database: &Path,
    protected: &[Identity],
    decoys: &[Identity],
) -> (Vec<Deletion>, Vec<Deletion>) {
    let all = deletions(database);
    for decoy in decoys {
        assert!(
            all.iter().any(|d| decoy.names(d)),
            "decoy {decoy:?} was not deleted: {all:?}"
        );
    }
    all.into_iter()
        .partition(|d| !protected.iter().any(|p| p.names(d)) && decoys.iter().any(|e| e.names(d)))
}
