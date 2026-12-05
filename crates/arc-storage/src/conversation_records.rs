//! SRS 14.4 `conversation_records` (migration 0017; conversation-cache
//! contract, wave 1; Lane A owns it from wave 2).
//!
//! Metadata only: the 64-hex hook session digest, a record fingerprint, the
//! size, the last activity and the vendor format version, keyed by the
//! record's `resource_objects` row. No conversation text and no path is
//! stored here; the record path lives in `resource_objects.canonical_path`
//! and its masked form in `gc_operations.masked_path`.
use crate::jobs::{JobError, JobResult};
use rusqlite::{params, Connection, OptionalExtension};

const MAX: u64 = arc_ipc::jobs::MAX_TIMESTAMP;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub resource_id: String,
    pub session_key: String,
    pub record_fingerprint: String,
    pub size_bytes: u64,
    pub last_activity_at_ms: u64,
    pub vendor_format_version: String,
}

/// Insert or replace the metadata of one record.
pub fn upsert(connection: &Connection, record: &Record) -> JobResult<()> {
    if record.size_bytes > MAX || record.last_activity_at_ms > MAX {
        return Err(JobError::InvalidRequest);
    }
    connection.execute(
        "INSERT INTO conversation_records(resource_id,session_key,record_fingerprint,size_bytes,
         last_activity_at,vendor_format_version) VALUES(?1,?2,?3,?4,?5,?6)
         ON CONFLICT(resource_id) DO UPDATE SET session_key=excluded.session_key,
         record_fingerprint=excluded.record_fingerprint,size_bytes=excluded.size_bytes,
         last_activity_at=excluded.last_activity_at,
         vendor_format_version=excluded.vendor_format_version",
        params![
            record.resource_id,
            record.session_key,
            record.record_fingerprint,
            record.size_bytes as i64,
            record.last_activity_at_ms as i64,
            record.vendor_format_version
        ],
    )?;
    Ok(())
}

/// The metadata of one record, if recorded.
pub fn get(connection: &Connection, resource_id: &str) -> JobResult<Option<Record>> {
    let raw = connection
        .query_row(
            "SELECT session_key,record_fingerprint,size_bytes,last_activity_at,vendor_format_version
             FROM conversation_records WHERE resource_id=?1",
            [resource_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?;
    raw.map(
        |(session_key, record_fingerprint, size, last, vendor_format_version)| {
            let bad = |_| JobError::StorageFailure;
            Ok(Record {
                resource_id: resource_id.to_owned(),
                session_key,
                record_fingerprint,
                size_bytes: u64::try_from(size).map_err(bad)?,
                last_activity_at_ms: u64::try_from(last).map_err(bad)?,
                vendor_format_version,
            })
        },
    )
    .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gc_ledger::tests::TempDb;

    #[test]
    fn a_record_round_trips_and_the_table_has_only_metadata_columns() {
        let mut db = TempDb::new("conversation-records");
        let c = db.connection();
        let columns: Vec<String> = c
            .prepare("SELECT name FROM pragma_table_info('conversation_records') ORDER BY cid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            columns,
            [
                "resource_id",
                "session_key",
                "record_fingerprint",
                "size_bytes",
                "last_activity_at",
                "vendor_format_version"
            ]
        );
        c.execute(
            "INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,
             created_at,protected,state) VALUES('r','conversation_record','/h/t.jsonl','PROVEN',1,0,'TRACKED')",
            [],
        )
        .unwrap();
        let record = Record {
            resource_id: "r".into(),
            session_key: "ab".repeat(32),
            record_fingerprint: "1:2:10".into(),
            size_bytes: 10,
            last_activity_at_ms: 5,
            vendor_format_version: "claude-code.jsonl.1".into(),
        };
        upsert(c, &record).unwrap();
        assert_eq!(get(c, "r").unwrap(), Some(record.clone()));
        let raw = Record {
            session_key: "raw-session-id".into(),
            ..record
        };
        assert!(upsert(c, &raw).is_err(), "only the 64-hex digest is stored");
    }
}
