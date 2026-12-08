//! `notifications.cleanup` (SRS 15.4 L2120, SRS 15.5; switch-catalogue
//! contract). [`read`] serves the stored summaries behind
//! `sweep.cleanup_summary` from `cleanup_summaries` (migration 0023).
//!
//! Recorder (switch-catalogue Lane C): a GC pass of one kind reads the
//! [`watermark`] of the audit log when it starts (holding that kind's pass
//! lock, so passes of one kind never overlap) and calls [`record_pass`]
//! when it ends. The summary is derived from the ledger itself, never from a
//! lane's own count: the `gc.delete.completed` rows (one per VERIFIED
//! delete, `gc_ledger::verified`/`outcomes::reclaimed`) of ledger rows of
//! that kind written after the watermark. Their reclaimed bytes are
//! `measured` when every row carries the measured before/after amounts,
//! else a labelled `estimate` (Docker and process reclaims). One row per
//! pass with at least one such delete while `notifications.cleanup` is ON
//! at the write; none while it is OFF (the `gc.*` counters are the same
//! rows, so they update either way), none for a scan-only pass, and a
//! retried record of the same pass is a no-op (`dedup_key`).
use crate::jobs::{JobError, JobResult};
use arc_ipc::{
    governor::GovernorSwitchKey,
    sweep::{
        cleanup_summary::{
            BytesBasis, CleanupSummaries, CleanupSummary, KindCount, MAX_SUMMARIES, SCHEMA_VERSION,
        },
        SweepKind,
    },
};
use rusqlite::{params, Connection, OptionalExtension};

/// The audit log position a pass starts after (`rowid`; 0 when empty).
pub fn watermark(connection: &Connection) -> JobResult<i64> {
    Ok(
        connection.query_row("SELECT COALESCE(MAX(rowid),0) FROM audit_events", [], |r| {
            r.get(0)
        })?,
    )
}

/// What a pass contributed, read from the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Completed {
    first: i64,
    last: i64,
    deleted: u64,
    bytes: u64,
    measured: bool,
}

fn completed(connection: &Connection, kind: SweepKind, from: i64) -> JobResult<Option<Completed>> {
    let sql = concat!(
        "SELECT MIN(a.rowid),MAX(a.rowid),COUNT(*),
         COALESCE(SUM(json_extract(a.payload_redacted_json,'$.reclaimed_bytes')),0),
         MIN(json_type(a.payload_redacted_json,'$.measured') IS 'object')
         FROM audit_events a JOIN gc_operations g ON g.id=a.entity_id
         WHERE a.rowid>?1 AND a.event_type=?2 AND ",
        crate::ledger_kind!("g"),
        "=?3"
    );
    let row = connection.query_row(
        sql,
        params![
            from,
            crate::audit::Class::GcDeleteCompleted.as_str(),
            kind.as_str()
        ],
        |r| {
            Ok((
                r.get::<_, Option<i64>>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<i64>>(4)?,
            ))
        },
    )?;
    let (Some(first), Some(last), count, bytes, measured) = row else {
        return Ok(None);
    };
    let unsigned = |v: i64| u64::try_from(v).map_err(|_| JobError::StorageFailure);
    Ok(Some(Completed {
        first,
        last,
        deleted: unsigned(count)?,
        bytes: unsigned(bytes)?,
        measured: measured == Some(1),
    }))
}

/// Record the cleanup summary of one `kind` pass that started at audit
/// position `from`. Returns the new summary's id, or `None` when nothing is
/// recorded: a scan-only pass, `notifications.cleanup` OFF, no VERIFIED
/// delete of that kind since `from`, or this pass already recorded.
pub fn record_pass(
    connection: &Connection,
    kind: SweepKind,
    from: i64,
    scan_only: bool,
    now: u64,
) -> JobResult<Option<u64>> {
    if scan_only || from < 0 || now > MAX_SAFE_INTEGER {
        return Ok(None);
    }
    if !crate::learning::state(connection, GovernorSwitchKey::CleanupNotifications)?.enabled {
        return Ok(None);
    }
    let Some(done) = completed(connection, kind, from)? else {
        return Ok(None);
    };
    let dedup_key = format!("pass:{}:{}-{}", kind.as_str(), done.first, done.last);
    let counts = serde_json::json!({ kind.as_str(): done.deleted }).to_string();
    let basis = if done.measured {
        "measured"
    } else {
        "estimate"
    };
    let id = connection
        .query_row(
            "INSERT INTO cleanup_summaries(dedup_key,recorded_at_ms,counts_json,reclaimed_bytes,bytes_basis)
             VALUES (?1,?2,?3,?4,?5) ON CONFLICT(dedup_key) DO NOTHING RETURNING id",
            params![
                dedup_key,
                now as i64,
                counts,
                done.bytes.min(MAX_SAFE_INTEGER) as i64,
                basis
            ],
            |r| r.get::<_, i64>(0),
        )
        .optional()?;
    id.map(|id| u64::try_from(id).map_err(|_| JobError::StorageFailure))
        .transpose()
}

const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// The switch and the newest [`MAX_SUMMARIES`] summaries, in the caller's
/// transaction.
pub fn read(connection: &Connection) -> JobResult<CleanupSummaries> {
    let enabled =
        crate::learning::state(connection, GovernorSwitchKey::CleanupNotifications)?.enabled;
    let mut statement = connection.prepare(
        "SELECT id,recorded_at_ms,counts_json,reclaimed_bytes,bytes_basis FROM cleanup_summaries
         ORDER BY recorded_at_ms DESC, id DESC LIMIT ?1",
    )?;
    let rows = statement.query_map([MAX_SUMMARIES as i64], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut summaries = Vec::new();
    for row in rows {
        let (id, at, counts, bytes, basis) = row?;
        let unsigned = |v: i64| u64::try_from(v).map_err(|_| JobError::StorageFailure);
        summaries.push(CleanupSummary {
            id: unsigned(id)?,
            recorded_at_ms: unsigned(at)?,
            counts: counts_of(&counts)?,
            reclaimed_bytes: unsigned(bytes)?,
            bytes_basis: match basis.as_str() {
                "measured" => BytesBasis::Measured,
                "estimate" => BytesBasis::Estimate,
                _ => return Err(JobError::StorageFailure),
            },
        });
    }
    let reply = CleanupSummaries {
        schema_version: SCHEMA_VERSION,
        enabled,
        summaries,
    };
    reply
        .is_valid()
        .then_some(reply)
        .ok_or(JobError::StorageFailure)
}

/// `counts_json` (`{"<kind>": <count>}`) in `SweepKind::ALL` order.
fn counts_of(json: &str) -> JobResult<Vec<KindCount>> {
    let map: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(json).map_err(|_| JobError::StorageFailure)?;
    let mut counts = Vec::new();
    for kind in SweepKind::ALL {
        if let Some(value) = map.get(kind.as_str()) {
            let deleted = value.as_u64().ok_or(JobError::StorageFailure)?;
            counts.push(KindCount { kind, deleted });
        }
    }
    (counts.len() == map.len())
        .then_some(counts)
        .ok_or(JobError::StorageFailure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gc_ledger::{self, outcomes, tests::TempDb, Candidate, Claim, Discovery};
    use arc_ipc::governor::SetGovernorSwitchRequest;

    /// One VERIFIED delete of `kind`: measured (`outcomes::reclaimed`) when
    /// `measured` is given, else an estimate (`gc_ledger::verified`).
    fn deleted(connection: &Connection, kind: SweepKind, name: &str, bytes: u64, measured: bool) {
        let candidate = Candidate {
            kind,
            resource_type: format!("{}_fixture", kind.as_str()),
            resource_identity: name.into(),
            canonical_path: Some(format!("/fixture/{name}")),
            canonical_file_identity: Some("1:2".into()),
            ownership_level: "PROVEN".into(),
            ownership_evidence: "managed birth".into(),
            gc_reason: "abandoned".into(),
            catalogue_class: "fixture".into(),
            masked_path: format!("~/{name}"),
            last_activity_at_ms: Some(10),
            last_activity_evidence: "newest mtime".into(),
            estimated: !measured,
            estimated_bytes: Some(bytes),
        };
        let Discovery::Found(row) = gc_ledger::discover(connection, &candidate, 20).unwrap() else {
            panic!("{name} was not newly found");
        };
        assert!(gc_ledger::eligible(connection, &row.id, 21).unwrap());
        assert_eq!(
            gc_ledger::claim(connection, &row.id, 22).unwrap(),
            Claim::Claimed
        );
        assert!(gc_ledger::revalidated(connection, &row.id, 23).unwrap());
        assert_eq!(
            gc_ledger::deleting(connection, &row.id, 24).unwrap(),
            Claim::Claimed
        );
        if measured {
            let amounts = outcomes::Measured {
                before_allocated: bytes,
                after_allocated: 0,
            };
            outcomes::reclaimed(connection, &row.id, amounts, 25).unwrap();
        } else {
            gc_ledger::verified(connection, &row.id, bytes, 25).unwrap();
        }
    }

    fn notifications(connection: &mut Connection, enabled: bool) {
        let revision = crate::learning::state(connection, GovernorSwitchKey::CleanupNotifications)
            .unwrap()
            .revision;
        let tx = connection.transaction().unwrap();
        let request = SetGovernorSwitchRequest {
            key: GovernorSwitchKey::CleanupNotifications,
            enabled,
            expected_revision: revision,
            mutation_id: format!("{revision}-{}", "c".repeat(32)),
        };
        crate::governor::set_switch(&tx, &request, 30).unwrap();
        tx.commit().unwrap();
    }

    fn rows(connection: &Connection) -> i64 {
        connection
            .query_row("SELECT count(*) FROM cleanup_summaries", [], |r| r.get(0))
            .unwrap()
    }

    /// One summary per pass from the ledger: only the pass's kind and only
    /// deletes after its watermark; a retried record is a no-op.
    #[test]
    fn a_pass_records_one_summary_of_its_own_verified_deletes() {
        let mut db = TempDb::new("cleanup-summary-record");
        let connection = db.connection();
        deleted(connection, SweepKind::Browser, "before", 7, true);
        let from = watermark(connection).unwrap();
        deleted(connection, SweepKind::Browser, "one", 100, true);
        deleted(connection, SweepKind::Cache, "other-kind", 9, true);
        deleted(connection, SweepKind::Browser, "two", 50, true);
        let id = record_pass(connection, SweepKind::Browser, from, false, 40).unwrap();
        assert!(id.is_some());
        assert_eq!(
            record_pass(connection, SweepKind::Browser, from, false, 41).unwrap(),
            None
        );
        let reply = read(connection).unwrap();
        assert_eq!(reply.summaries.len(), 1);
        let summary = &reply.summaries[0];
        assert_eq!(Some(summary.id), id);
        assert_eq!(summary.recorded_at_ms, 40);
        assert_eq!(
            summary.counts,
            [KindCount {
                kind: SweepKind::Browser,
                deleted: 2
            }]
        );
        assert_eq!(
            (summary.reclaimed_bytes, summary.bytes_basis),
            (150, BytesBasis::Measured)
        );
        // Nothing new since a later watermark: no summary.
        let later = watermark(connection).unwrap();
        assert_eq!(
            record_pass(connection, SweepKind::Browser, later, false, 42).unwrap(),
            None
        );
        assert_eq!(rows(connection), 1);
    }

    /// A reclaim without measured amounts (Docker, a process) labels the
    /// whole summary an estimate.
    #[test]
    fn an_unmeasured_reclaim_makes_the_summary_an_estimate() {
        let mut db = TempDb::new("cleanup-summary-estimate");
        let connection = db.connection();
        let from = watermark(connection).unwrap();
        deleted(connection, SweepKind::Docker, "measured", 10, true);
        deleted(connection, SweepKind::Docker, "volume", 4096, false);
        record_pass(connection, SweepKind::Docker, from, false, 50)
            .unwrap()
            .unwrap();
        let summary = read(connection).unwrap().summaries.remove(0);
        assert_eq!(
            (summary.reclaimed_bytes, summary.bytes_basis),
            (4106, BytesBasis::Estimate)
        );
    }

    /// `notifications.cleanup` OFF and a scan-only pass record nothing; ON
    /// again records the next pass, and earlier summaries stay readable.
    #[test]
    fn switch_off_and_scan_only_record_no_summary() {
        let mut db = TempDb::new("cleanup-summary-off");
        let connection = db.connection();
        let from = watermark(connection).unwrap();
        deleted(connection, SweepKind::Process, "orphan", 64, false);
        assert_eq!(
            record_pass(connection, SweepKind::Process, from, true, 60).unwrap(),
            None
        );
        notifications(connection, false);
        assert_eq!(
            record_pass(connection, SweepKind::Process, from, false, 61).unwrap(),
            None
        );
        assert_eq!(rows(connection), 0);
        assert!(!read(connection).unwrap().enabled);
        notifications(connection, true);
        let from = watermark(connection).unwrap();
        deleted(connection, SweepKind::Process, "next", 32, false);
        assert!(record_pass(connection, SweepKind::Process, from, false, 62)
            .unwrap()
            .is_some());
        assert_eq!(rows(connection), 1);
    }

    /// The read serves the committed switch and the stored rows in order;
    /// a row with an unknown kind is a storage failure, never a guess.
    #[test]
    fn the_read_reports_the_switch_and_stored_summaries_newest_first() {
        let mut db = TempDb::new("cleanup-summary-read");
        let connection = db.connection();
        let empty = read(connection).unwrap();
        assert!(empty.enabled && empty.summaries.is_empty());
        connection
            .execute_batch(
                "INSERT INTO cleanup_summaries(dedup_key,recorded_at_ms,counts_json,reclaimed_bytes,bytes_basis)
                 VALUES ('a',10,'{\"cache\":1,\"browser\":2}',100,'measured'),
                        ('b',20,'{\"process\":3}',0,'estimate');",
            )
            .unwrap();
        let reply = read(connection).unwrap();
        assert_eq!(reply.summaries.len(), 2);
        assert_eq!(reply.summaries[0].recorded_at_ms, 20);
        assert_eq!(reply.summaries[0].bytes_basis, BytesBasis::Estimate);
        assert_eq!(
            reply.summaries[1].counts,
            [
                KindCount {
                    kind: SweepKind::Browser,
                    deleted: 2
                },
                KindCount {
                    kind: SweepKind::Cache,
                    deleted: 1
                }
            ]
        );
        assert!(connection
            .execute(
                "INSERT INTO cleanup_summaries(dedup_key,recorded_at_ms,counts_json,reclaimed_bytes,bytes_basis)
                 VALUES ('a',30,'{}',0,'measured')",
                [],
            )
            .is_err(), "dedup_key is unique");
        connection
            .execute_batch(
                "INSERT INTO cleanup_summaries(dedup_key,recorded_at_ms,counts_json,reclaimed_bytes,bytes_basis)
                 VALUES ('c',30,'{\"other\":1}',0,'measured');",
            )
            .unwrap();
        assert!(read(connection).is_err());
    }
}
