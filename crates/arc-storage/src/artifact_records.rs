//! SRS 14.4 `artifact_records` (migration 0017; conversation-cache
//! contract, wave 1; Lane B owns it from wave 2).
//!
//! One row per cache or artifact `resource_objects` row: the ARC-tracked
//! job that created it (`created_by`), its size, whether it is
//! reproducible, its protection state (`UNPROTECTED`, `PROTECTED`, `SHARED`)
//! and its `device:inode` file identity, plus the catalogue class, the use
//! count and rebuild cost of the SWP-023 ranking, and the newest mtime and
//! observation time incremental rescans compare against.
use crate::jobs::{JobError, JobResult};
use rusqlite::{params, Connection, OptionalExtension};

const MAX: u64 = arc_ipc::jobs::MAX_TIMESTAMP;
pub const PROTECTION_STATES: [&str; 3] = ["UNPROTECTED", "PROTECTED", "SHARED"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub resource_id: String,
    pub created_by: String,
    pub size_bytes: u64,
    pub reproducible: bool,
    pub protection_state: String,
    pub file_identity: String,
    pub catalogue_class: String,
    pub use_count: u64,
    pub rebuild_cost: Option<u64>,
    pub newest_mtime_at_ms: Option<u64>,
    pub observed_at_ms: u64,
}

/// Insert or replace one artifact's record.
pub fn upsert(connection: &Connection, r: &Record) -> JobResult<()> {
    let numbers = [r.size_bytes, r.use_count, r.observed_at_ms];
    if numbers
        .into_iter()
        .chain(r.rebuild_cost)
        .chain(r.newest_mtime_at_ms)
        .any(|n| n > MAX)
        || !PROTECTION_STATES.contains(&r.protection_state.as_str())
    {
        return Err(JobError::InvalidRequest);
    }
    connection.execute(
        "INSERT INTO artifact_records(resource_id,created_by,size_bytes,reproducible,
         protection_state,file_identity,catalogue_class,use_count,rebuild_cost,newest_mtime_at,
         observed_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
         ON CONFLICT(resource_id) DO UPDATE SET created_by=excluded.created_by,
         size_bytes=excluded.size_bytes,reproducible=excluded.reproducible,
         protection_state=excluded.protection_state,file_identity=excluded.file_identity,
         catalogue_class=excluded.catalogue_class,use_count=excluded.use_count,
         rebuild_cost=excluded.rebuild_cost,newest_mtime_at=excluded.newest_mtime_at,
         observed_at=excluded.observed_at",
        params![
            r.resource_id,
            r.created_by,
            r.size_bytes as i64,
            r.reproducible,
            r.protection_state,
            r.file_identity,
            r.catalogue_class,
            r.use_count as i64,
            r.rebuild_cost.map(|v| v as i64),
            r.newest_mtime_at_ms.map(|v| v as i64),
            r.observed_at_ms as i64
        ],
    )?;
    Ok(())
}

const COLUMNS: &str = "a.resource_id,a.created_by,a.size_bytes,a.reproducible,
    a.protection_state,a.file_identity,a.catalogue_class,a.use_count,a.rebuild_cost,
    a.newest_mtime_at,a.observed_at";

/// The record whose columns start at index `at` of `r`.
fn row_at(r: &rusqlite::Row<'_>, at: usize) -> rusqlite::Result<Record> {
    let n = |i: usize| -> rusqlite::Result<u64> {
        let value: i64 = r.get(at + i)?;
        u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(at + i, value))
    };
    let optional = |i: usize| -> rusqlite::Result<Option<u64>> {
        let value: Option<i64> = r.get(at + i)?;
        value
            .map(|v| {
                u64::try_from(v).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(at + i, v))
            })
            .transpose()
    };
    Ok(Record {
        resource_id: r.get(at)?,
        created_by: r.get(at + 1)?,
        size_bytes: n(2)?,
        reproducible: r.get(at + 3)?,
        protection_state: r.get(at + 4)?,
        file_identity: r.get(at + 5)?,
        catalogue_class: r.get(at + 6)?,
        use_count: n(7)?,
        rebuild_cost: optional(8)?,
        newest_mtime_at_ms: optional(9)?,
        observed_at_ms: n(10)?,
    })
}

/// One artifact's record, if recorded.
pub fn get(connection: &Connection, resource_id: &str) -> JobResult<Option<Record>> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM artifact_records a WHERE a.resource_id=?1"),
            [resource_id],
            |r| row_at(r, 0),
        )
        .optional()?)
}

/// Every record whose resource has one of `resource_types`, keyed by its
/// `resource_objects.resource_identity` (incremental rescans, Lane B).
pub fn by_identity(
    connection: &Connection,
    resource_types: &[&str],
) -> JobResult<Vec<(String, Record)>> {
    let mut found = Vec::new();
    for resource_type in resource_types {
        let mut statement = connection.prepare_cached(&format!(
            "SELECT r.resource_identity,{COLUMNS} FROM artifact_records a
             JOIN resource_objects r ON r.id=a.resource_id WHERE r.resource_type=?1
             ORDER BY r.resource_identity"
        ))?;
        let rows = statement.query_map([resource_type], |r| Ok((r.get(0)?, row_at(r, 1)?)))?;
        for entry in rows {
            found.push(entry?);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gc_ledger::tests::TempDb;

    #[test]
    fn a_record_round_trips_and_its_protection_state_is_bounded() {
        let mut db = TempDb::new("artifact-records");
        let c = db.connection();
        c.execute(
            "INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,
             created_at,protected,state) VALUES('r','cache_dir','/w/target','PROVEN',1,0,'TRACKED')",
            [],
        )
        .unwrap();
        let record = Record {
            resource_id: "r".into(),
            created_by: "0123456789abcdef0123456789abcdef".into(),
            size_bytes: 4096,
            reproducible: true,
            protection_state: "SHARED".into(),
            file_identity: "1:2".into(),
            catalogue_class: "build_output".into(),
            use_count: 3,
            rebuild_cost: Some(7),
            newest_mtime_at_ms: Some(9),
            observed_at_ms: 11,
        };
        upsert(c, &record).unwrap();
        assert_eq!(get(c, "r").unwrap(), Some(record.clone()));
        assert_eq!(
            by_identity(c, &["cache_dir", "other"]).unwrap(),
            [("/w/target".to_owned(), record.clone())]
        );
        let unknown = Record {
            protection_state: "MAYBE".into(),
            ..record
        };
        assert_eq!(upsert(c, &unknown), Err(JobError::InvalidRequest));
        assert_eq!(get(c, "missing").unwrap(), None);
    }
}
