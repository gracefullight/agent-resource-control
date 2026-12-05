//! Whether a foreground Traffic job is waiting (conversation-cache
//! contract, wave 1). Read-only.
//!
//! Every Traffic job is foreground work started by an agent or the user; GC
//! passes are never Traffic jobs. A background GC pass (Lane B, SWP-019)
//! reads [`foreground_queued`] at its unit boundaries and yields while it is
//! true. The read uses `idx_traffic_fifo` (state, sequence).
use crate::jobs::JobResult;
use rusqlite::Connection;

/// True while at least one `traffic_entries` row is `QUEUED`.
pub fn foreground_queued(connection: &Connection) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM traffic_entries WHERE state='QUEUED')",
        [],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gc_ledger::tests::TempDb;

    #[test]
    fn only_a_queued_entry_reads_as_a_waiting_foreground_job() {
        let mut db = TempDb::new("traffic-waiting");
        let c = db.connection();
        assert!(!foreground_queued(c).unwrap());
        c.execute_batch(
            "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at)
             VALUES('0123456789abcdef0123456789abcdef','BUILD','LOCAL','OBSERVE','QUEUED',1);
             INSERT INTO traffic_entries(job_id,state,queued_at_ms)
             VALUES('0123456789abcdef0123456789abcdef','QUEUED',1);",
        )
        .unwrap();
        assert!(foreground_queued(c).unwrap());
        c.execute_batch("UPDATE traffic_entries SET state='CANCELLED'")
            .unwrap();
        assert!(!foreground_queued(c).unwrap());
    }
}
