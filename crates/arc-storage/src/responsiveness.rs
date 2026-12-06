//! Responsiveness probe latency samples (Phase 4 closeout; MET-029, G-04
//! item 1; migration `0021_responsiveness`).
//!
//! [`record`] stores one arm's batch (`meter.responsiveness.record`): every
//! sample row and exactly one `meter.responsiveness.arm` audit row carrying
//! the arm's summary, in one IMMEDIATE transaction, so a refused batch
//! leaves nothing behind. [`summary`] answers the stored sample count and
//! the nearest-rank P50 and P95 of one run and arm (`meter.responsiveness`).
//! [`expire`] is the daemon retention pass. The daemon runs all three on its
//! single writer. Values are stored as measured; nothing is derived here
//! beyond the two percentiles.
use crate::{
    audit::{self, Class, Event, Severity},
    jobs::{JobError, JobResult},
};
use arc_ipc::meter::responsiveness::RecordBatch;
use rusqlite::{params, Connection, TransactionBehavior};
use serde_json::json;

/// Samples older than this are deleted by the daemon's retention pass.
pub const RETENTION_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// Rows deleted per [`expire`] call.
pub const MAX_EXPIRY_BATCH: usize = 4096;

/// The stored latency of one run and arm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub sample_count: u32,
    /// `None` only when `sample_count` is zero.
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
}

/// Store one arm of one run: the samples and one audit row, or nothing.
/// A run and arm is recorded once; a second batch is a [`JobError::Conflict`].
/// Returns the number of sample rows written.
pub fn record(connection: &mut Connection, batch: &RecordBatch, now_ms: u64) -> JobResult<u32> {
    if now_ms > arc_ipc::jobs::MAX_TIMESTAMP || !batch.is_valid() {
        return Err(JobError::InvalidRequest);
    }
    let arm = batch.arm.as_str();
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: i64 = tx.query_row(
        "SELECT (SELECT count(*) FROM responsiveness_samples WHERE run_id=?1 AND arm=?2)
              + (SELECT count(*) FROM audit_events WHERE event_type=?3 AND entity_id=?1
                 AND json_extract(payload_redacted_json,'$.arm')=?2)",
        params![batch.run_id, arm, Class::ResponsivenessArm.as_str()],
        |row| row.get(0),
    )?;
    if existing > 0 {
        return Err(JobError::Conflict);
    }
    {
        let mut insert = tx.prepare(
            "INSERT INTO responsiveness_samples(run_id,arm,sample_index,requested_at_ms,
               completed_at_ms,latency_ms,recorded_at_ms) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        )?;
        for sample in &batch.samples {
            insert.execute(params![
                batch.run_id,
                arm,
                sample.index,
                sample.requested_at_ms as i64,
                sample.completed_at_ms as i64,
                sample.latency_ms,
                now_ms as i64,
            ])?;
        }
    }
    let summary = &batch.summary;
    audit::append(
        &tx,
        &Event {
            class: Class::ResponsivenessArm,
            severity: Severity::Info,
            entity_id: Some(batch.run_id.clone()),
            payload_redacted: Some(json!({
                "arm": arm,
                "sample_count": batch.samples.len(),
                "runs": summary.runs,
                "completed": summary.completed,
                "exit_codes": summary.exit_codes,
                "wall_ms": summary.wall_ms,
                "cpu_core_seconds": summary.cpu_core_seconds,
                "peak_rss_bytes": summary.peak_rss_bytes,
            })),
            created_at_ms: now_ms,
        },
    )?;
    tx.commit()?;
    Ok(batch.samples.len() as u32)
}

/// The stored sample count, P50 and P95 of one run and arm.
pub fn summary(connection: &Connection, run_id: &str, arm: &str) -> JobResult<Summary> {
    let mut statement = connection.prepare(
        "SELECT latency_ms FROM responsiveness_samples WHERE run_id=?1 AND arm=?2
         ORDER BY latency_ms",
    )?;
    let sorted = statement
        .query_map(params![run_id, arm], |row| row.get::<_, f64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Summary {
        sample_count: u32::try_from(sorted.len()).map_err(|_| JobError::StorageFailure)?,
        p50_ms: nearest_rank(&sorted, 50),
        p95_ms: nearest_rank(&sorted, 95),
    })
}

/// The nearest-rank `percent` percentile of ascending `sorted` values.
pub fn nearest_rank(sorted: &[f64], percent: usize) -> Option<f64> {
    if sorted.is_empty() || percent == 0 || percent > 100 {
        return None;
    }
    let rank = (sorted.len() * percent).div_ceil(100);
    sorted.get(rank.max(1) - 1).copied()
}

/// Delete at most [`MAX_EXPIRY_BATCH`] samples recorded before
/// `now - RETENTION_MS`, oldest first, in one IMMEDIATE transaction.
pub fn expire(connection: &mut Connection, now_ms: u64) -> JobResult<usize> {
    if now_ms > arc_ipc::jobs::MAX_TIMESTAMP {
        return Err(JobError::InvalidRequest);
    }
    let Some(cutoff) = now_ms.checked_sub(RETENTION_MS) else {
        return Ok(0);
    };
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let deleted = tx.execute(
        "DELETE FROM responsiveness_samples WHERE (run_id, arm, sample_index) IN
           (SELECT run_id, arm, sample_index FROM responsiveness_samples
            WHERE recorded_at_ms < ?1 ORDER BY recorded_at_ms LIMIT ?2)",
        params![cutoff as i64, MAX_EXPIRY_BATCH as i64],
    )?;
    tx.commit()?;
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::meter::responsiveness::{Arm, ArmSummary, LatencySample};

    fn insert(c: &Connection, index: i64, recorded: i64) {
        c.execute(
            "INSERT INTO responsiveness_samples VALUES('run-1','off',?1,?2,?2,1.5,?2)",
            params![index, recorded],
        )
        .unwrap();
    }

    fn batch(arm: Arm, latencies: &[f64]) -> RecordBatch {
        RecordBatch {
            run_id: "run-2".into(),
            arm,
            samples: latencies
                .iter()
                .enumerate()
                .map(|(i, &latency_ms)| LatencySample {
                    index: i as u32,
                    requested_at_ms: 100 + i as u64,
                    completed_at_ms: 101 + i as u64,
                    latency_ms,
                })
                .collect(),
            summary: ArmSummary {
                runs: 2,
                completed: 1,
                exit_codes: vec![Some(0), Some(3)],
                wall_ms: 40,
                cpu_core_seconds: 0.25,
                peak_rss_bytes: Some(4096),
            },
        }
    }

    #[test]
    fn retention_deletes_only_samples_older_than_the_window() {
        let mut db = crate::gc_ledger::tests::TempDb::new("responsiveness-retention");
        let c = db.connection();
        let now = RETENTION_MS + 10_000;
        insert(c, 0, 9_999);
        insert(c, 1, 10_000);
        assert_eq!(expire(c, now).unwrap(), 1);
        assert_eq!(expire(c, now).unwrap(), 0);
        let left: i64 = c
            .query_row("SELECT sample_index FROM responsiveness_samples", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(left, 1);
        assert_eq!(expire(c, 5).unwrap(), 0);
    }

    #[test]
    fn nearest_rank_percentiles_are_stored_values() {
        let values: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(nearest_rank(&values, 50), Some(10.0));
        assert_eq!(nearest_rank(&values, 95), Some(19.0));
        assert_eq!(nearest_rank(&[7.5], 95), Some(7.5));
        assert_eq!(nearest_rank(&[], 50), None);
    }

    #[test]
    fn one_batch_writes_every_sample_and_one_audit_row_once() {
        let mut db = crate::gc_ledger::tests::TempDb::new("responsiveness-record");
        let c = db.connection();
        let off = batch(Arm::Off, &[3.0, 1.0, 2.0, 4.0]);
        assert_eq!(record(c, &off, 1_000).unwrap(), 4);
        assert_eq!(record(c, &off, 1_001), Err(JobError::Conflict));
        assert_eq!(record(c, &batch(Arm::On, &[0.5]), 1_002).unwrap(), 1);
        let stored = summary(c, "run-2", "off").unwrap();
        assert_eq!(
            stored,
            Summary {
                sample_count: 4,
                p50_ms: Some(2.0),
                p95_ms: Some(4.0)
            }
        );
        let empty = summary(c, "run-9", "off").unwrap();
        assert_eq!(
            (empty.sample_count, empty.p50_ms, empty.p95_ms),
            (0, None, None)
        );
        let rows: Vec<(String, String)> = c
            .prepare(
                "SELECT json_extract(payload_redacted_json,'$.arm'),
                        json_extract(payload_redacted_json,'$.exit_codes')
                 FROM audit_events WHERE event_type='meter.responsiveness.arm'
                 AND entity_id='run-2' ORDER BY created_at",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                ("off".to_owned(), "[0,3]".to_owned()),
                ("on".to_owned(), "[0,3]".to_owned())
            ]
        );
        let policy: i64 = c
            .query_row(
                "SELECT count(*) FROM audit_events WHERE event_type='policy.changed'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(policy, 0);
    }
}
