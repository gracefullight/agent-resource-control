//! `gc.process.terminated` (SRS 10.2, MET-020; headless-Sweeper contract,
//! implemented by the metrics lane).
use super::{DecisionState, GC_REASON, RESOURCE_TYPE};
use crate::jobs::{JobError, JobResult};
use rusqlite::{params, Connection};

/// The persisted reason the Reaper records only after the wrapper's consuming
/// wait reported the exit of a process whose signal it had accepted.
pub const CONFIRMED_REASON: &str = "TERMINATION_CONFIRMED";

/// Distinct managed-process resources whose persisted Reaper decisions
/// include `RECLAIMED` with reason `TERMINATION_CONFIRMED`. Read-only and
/// restricted to the Reaper's own managed-child records: Project and Docker
/// ledger rows, signal claims (`TERMINATING`), unconfirmed or unattributed
/// outcomes and protected decisions never count, and a resource counts once
/// however many passes or restarts observed it. A failed read is an error,
/// never zero.
pub fn confirmed_terminations(connection: &Connection) -> JobResult<u64> {
    let count: i64 = connection.query_row(
        "SELECT count(DISTINCT g.resource_id) FROM gc_operations g \
         JOIN resource_objects r ON r.id=g.resource_id \
         WHERE r.resource_type=?1 AND g.gc_reason=?2 AND g.state=?3 AND g.error_code=?4",
        params![
            RESOURCE_TYPE,
            GC_REASON,
            DecisionState::Reclaimed.code(),
            CONFIRMED_REASON
        ],
        |row| row.get(0),
    )?;
    u64::try_from(count).map_err(|_| JobError::StorageFailure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Database(PathBuf);
    impl Database {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "arc-reaper-metric-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir.join("test.sqlite3"))
        }
        fn open(&self) -> Connection {
            crate::open_and_migrate(&self.0).unwrap()
        }
    }
    impl Drop for Database {
        fn drop(&mut self) {
            fs::remove_dir_all(self.0.parent().unwrap()).unwrap();
        }
    }

    fn resource(c: &Connection, id: &str, kind: &str) {
        c.execute(
            "INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,created_at,protected,state) VALUES(?1,?2,?1,'PROVEN',1,0,'RECLAIMED')",
            params![id, kind],
        )
        .unwrap();
    }
    fn operation(c: &Connection, n: u32, id: &str, reason: &str, state: &str, code: &str) {
        c.execute(
            "INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,started_at,error_code) VALUES(?1,?2,?3,'{}',?4,1,?5)",
            params![format!("op-{n}"), id, reason, state, code],
        )
        .unwrap();
    }

    #[test]
    fn only_distinct_confirmed_managed_process_reclaims_count() {
        let db = Database::new();
        let c = db.open();
        assert_eq!(confirmed_terminations(&c).unwrap(), 0);
        resource(&c, "process:a", RESOURCE_TYPE);
        operation(
            &c,
            1,
            "process:a",
            GC_REASON,
            "TERMINATING",
            "SIGTERM_REQUESTED",
        );
        assert_eq!(confirmed_terminations(&c).unwrap(), 0, "a signal alone");
        operation(&c, 2, "process:a", GC_REASON, "RECLAIMED", CONFIRMED_REASON);
        assert_eq!(confirmed_terminations(&c).unwrap(), 1);
        // A duplicated confirmation for the same resource counts once.
        operation(&c, 3, "process:a", GC_REASON, "RECLAIMED", CONFIRMED_REASON);
        assert_eq!(confirmed_terminations(&c).unwrap(), 1);
        // Unconfirmed, unattributed and protected decisions never count.
        resource(&c, "process:b", RESOURCE_TYPE);
        operation(
            &c,
            4,
            "process:b",
            GC_REASON,
            "PARTIAL_FAILURE",
            "TERMINATION_UNCONFIRMED",
        );
        operation(
            &c,
            5,
            "process:b",
            GC_REASON,
            "PARTIAL_FAILURE",
            "TERMINATION_UNATTRIBUTED",
        );
        operation(&c, 6, "process:b", GC_REASON, "BLOCKED", "PROTECTED");
        // Another ledger's row with the same state and code is not a process.
        resource(&c, "project:x", "PROJECT_ARTIFACT");
        operation(
            &c,
            7,
            "project:x",
            "PROJECT_INACTIVE",
            "RECLAIMED",
            CONFIRMED_REASON,
        );
        resource(&c, "process:c", RESOURCE_TYPE);
        operation(
            &c,
            8,
            "process:c",
            "OTHER_REASON",
            "RECLAIMED",
            CONFIRMED_REASON,
        );
        assert_eq!(confirmed_terminations(&c).unwrap(), 1);
        resource(&c, "process:d", RESOURCE_TYPE);
        operation(&c, 9, "process:d", GC_REASON, "RECLAIMED", CONFIRMED_REASON);
        assert_eq!(confirmed_terminations(&c).unwrap(), 2);
    }

    #[test]
    fn a_failed_read_is_an_error_not_zero() {
        let db = Database::new();
        let c = db.open();
        c.execute_batch("DROP TABLE gc_operations").unwrap();
        assert!(confirmed_terminations(&c).is_err());
    }
}
