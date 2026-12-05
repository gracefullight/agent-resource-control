//! Per-root figures derived from the ledger (SRS 12.14: Activity shows the
//! candidate, its protection and the measured reclaim). A ledger row is
//! correlated to its registered root through the root path that the scan
//! stored in the resource's `canonical_file_identity` (`$.root.path`), the
//! same key [`super::protect_changed_root`] uses, so no schema change is
//! needed and a root only counts rows found under its own canonical path.
//! Other lanes store a plain fingerprint there, so it is read as JSON only
//! when it is JSON.
use crate::jobs::JobResult;
use rusqlite::Connection;

/// What the ledger holds for one registered root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Figures {
    /// Recorded, unprotected and not yet deleted.
    pub candidates: u64,
    /// Currently kept by a protection reason.
    pub protected: u64,
    /// The most frequent protection reason (ties: alphabetical).
    pub top_protection_reason: Option<String>,
    /// Bytes measured as reclaimed by deletions under this root.
    pub reclaimed_bytes: u64,
}

const ROWS: &str = "FROM gc_operations g JOIN resource_objects r ON r.id=g.resource_id
    WHERE g.ledger_kind='project'
      AND CASE WHEN json_valid(r.canonical_file_identity)
               THEN json_extract(r.canonical_file_identity,'$.root.path') END=?1";

fn count(connection: &Connection, filter: &str, root: &str) -> JobResult<u64> {
    let count: i64 = connection.query_row(
        &format!("SELECT count(*) {ROWS} AND {filter}"),
        [root],
        |row| row.get(0),
    )?;
    Ok(u64::try_from(count).unwrap_or(0))
}

/// The figures of the root registered at `canonical_path`.
pub fn root_figures(connection: &Connection, canonical_path: &str) -> JobResult<Figures> {
    let candidates = count(
        connection,
        "g.protection_reason IS NULL AND g.state<>'VERIFIED'",
        canonical_path,
    )?;
    let protected = count(
        connection,
        "g.protection_reason IS NOT NULL",
        canonical_path,
    )?;
    let top_protection_reason = rusqlite::OptionalExtension::optional(connection.query_row(
        &format!(
            "SELECT g.protection_reason {ROWS} AND g.protection_reason IS NOT NULL
             GROUP BY g.protection_reason ORDER BY count(*) DESC,g.protection_reason LIMIT 1"
        ),
        [canonical_path],
        |row| row.get::<_, String>(0),
    ))?;
    let reclaimed: i64 = connection.query_row(
        &format!("SELECT coalesce(sum(g.reclaimed_allocated_bytes),0) {ROWS}"),
        [canonical_path],
        |row| row.get(0),
    )?;
    Ok(Figures {
        candidates,
        protected,
        top_protection_reason,
        reclaimed_bytes: u64::try_from(reclaimed).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gc_ledger::{self, tests::TempDb, Candidate};
    use arc_ipc::sweep::SweepKind;

    fn candidate(root: &str, name: &str, bytes: u64) -> Candidate {
        let identity = format!(
            r#"{{"version":1,"root":{{"path":"{root}","device":1,"inode":2}},"repository":"{root}/app","members":[]}}"#
        );
        Candidate {
            kind: SweepKind::Project,
            resource_type: "project_build_output".into(),
            resource_identity: format!("{root}/app/{name}"),
            canonical_path: Some(format!("{root}/app/{name}")),
            canonical_file_identity: Some(identity),
            ownership_level: "A/Declared".into(),
            ownership_evidence: "registered root".into(),
            gc_reason: "stale build output".into(),
            catalogue_class: "build_output".into(),
            masked_path: format!("~/app/{name}"),
            last_activity_at_ms: Some(10),
            last_activity_evidence: "tree mtime 31 days ago".into(),
            estimated: false,
            estimated_bytes: Some(bytes),
        }
    }

    fn row(connection: &Connection, root: &str, name: &str, bytes: u64) -> String {
        match gc_ledger::discover(connection, &candidate(root, name, bytes), 100).unwrap() {
            gc_ledger::Discovery::Found(row) => row.id,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn figures_are_counted_per_root_from_the_ledger() {
        let mut db = TempDb::new("roots-figures");
        let c = db.connection();
        // Root /w/a: one pending candidate, three protected (two for the
        // same reason) and one deleted for 8192 bytes.
        row(c, "/w/a", "target", 10);
        for (name, reason) in [
            ("dist", "open file"),
            ("build", "open file"),
            (".next", "active process"),
        ] {
            let id = row(c, "/w/a", name, 10);
            gc_ledger::protect(c, &id, reason, 101).unwrap();
        }
        let deleted = row(c, "/w/a", "out", 10);
        assert!(gc_ledger::eligible(c, &deleted, 101).unwrap());
        assert_eq!(
            gc_ledger::claim(c, &deleted, 102).unwrap(),
            gc_ledger::Claim::Claimed
        );
        assert!(gc_ledger::revalidated(c, &deleted, 103).unwrap());
        gc_ledger::deleting(c, &deleted, 104).unwrap();
        gc_ledger::verified(c, &deleted, 8192, 105).unwrap();
        // A Docker row keeps a plain fingerprint, which never breaks the read.
        let mut docker = candidate("/w/a", "image", 1);
        docker.kind = SweepKind::Docker;
        docker.resource_type = "docker_image".into();
        docker.canonical_file_identity = Some("sha256:0123".into());
        gc_ledger::discover(c, &docker, 100).unwrap();
        // Root /w/ab shares a prefix but is a different root: one pending.
        row(c, "/w/ab", "target", 10);

        let a = root_figures(c, "/w/a").unwrap();
        assert_eq!(
            (
                a.candidates,
                a.protected,
                a.top_protection_reason.as_deref(),
                a.reclaimed_bytes
            ),
            (1, 3, Some("open file"), 8192)
        );
        let ab = root_figures(c, "/w/ab").unwrap();
        assert_eq!((ab.candidates, ab.protected, ab.reclaimed_bytes), (1, 0, 0));
        assert_eq!(ab.top_protection_reason, None);
        assert_eq!(root_figures(c, "/w/none").unwrap(), Figures::default());
    }
}
