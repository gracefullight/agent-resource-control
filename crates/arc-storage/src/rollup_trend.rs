//! Lane C (task-2c): the Meter trend read (MTR-011) over retained rollups
//! and raw samples (`arc_ipc::meter::trend` freezes the buckets).
//!
//! Hour has 60 minute buckets, Day has 24 hour buckets, Week has 7 day
//! buckets, and Month has 30 day buckets in the UTC-aligned window
//! `[start_ms, end_ms)`. Retention adds rollups and deletes consumed
//! samples atomically, so one read can combine both sources. Empty buckets
//! and metrics without observations stay null.
use crate::jobs::{JobError, JobResult};
use arc_ipc::meter::trend::{TrendBucket, TrendQuery, TrendResult, SCHEMA_VERSION};
use rusqlite::{params, Connection};
use std::collections::HashMap;

type Row = (Option<f64>, Option<u64>, Option<u64>, u64);

// Match rollup's forward deltas, including a successor outside the window.
// A sweep can straddle a retention batch, so add its pending RSS before
// computing the peak. Match rollup's distinct-job count by adding only
// jobs missing from recorded membership. Keep stored counts for older
// buckets whose historical membership is unknown.
const BUCKETS_SQL: &str = "
    WITH samples AS MATERIALIZED (
        SELECT CAST(s.timestamp_ns AS INTEGER)/1000000/?2*?2 AS bucket,
            s.timestamp_ns AS ts, s.job_id, s.rss_bytes,
            max(CAST(n.cpu_time_ns AS INTEGER)-CAST(s.cpu_time_ns AS INTEGER),0) AS cpu_ns,
            max(n.disk_write_bytes-s.disk_write_bytes,0) AS written
        FROM resource_samples s LEFT JOIN resource_samples n ON n.id=(
            CASE WHEN s.process_identity IS NULL THEN NULL ELSE (
                SELECT x.id FROM resource_samples x WHERE x.job_id IS s.job_id
                    AND x.process_identity=s.process_identity AND x.timestamp_ns>s.timestamp_ns
                    AND length(x.timestamp_ns)=19 ORDER BY x.timestamp_ns LIMIT 1) END)
        WHERE s.timestamp_ns>=?3 AND s.timestamp_ns<?4 AND length(s.timestamp_ns)=19
    ), sweeps AS (
        SELECT bucket,ts,sum(rss_bytes) AS rss,sum(cpu_ns) AS cpu_ns,sum(written) AS written
        FROM samples GROUP BY bucket,ts
    ), usage AS (
        SELECT s.bucket,sum(s.cpu_ns)/1e9 AS cpu,sum(s.written) AS written,
            max(CASE WHEN p.rss IS NULL THEN s.rss ELSE p.rss+coalesce(s.rss,0) END) AS rss
        FROM sweeps s LEFT JOIN resource_rollup_pending_sweeps p ON p.ts=s.ts
        GROUP BY s.bucket
    ), new_jobs AS (
        SELECT j.bucket,count(*) AS jobs
        FROM (SELECT DISTINCT bucket,job_id FROM samples WHERE job_id IS NOT NULL) j
        WHERE NOT EXISTS (SELECT 1 FROM resource_rollup_jobs m
            WHERE m.granularity=?1 AND m.bucket_start_ms=j.bucket AND m.job_id=j.job_id)
        GROUP BY j.bucket
    ), readings AS (
        SELECT bucket_start_ms AS bucket,cpu_core_seconds AS cpu,
            peak_rss_bytes AS rss,disk_write_bytes AS written,job_count AS jobs
        FROM resource_rollups WHERE granularity=?1 AND bucket_start_ms>=?5 AND bucket_start_ms<?6
        UNION ALL
        SELECT u.bucket,u.cpu,u.rss,u.written,coalesce(j.jobs,0)
        FROM usage u LEFT JOIN new_jobs j ON j.bucket=u.bucket
    )
    SELECT bucket,sum(cpu),max(rss),sum(written),sum(jobs) FROM readings GROUP BY bucket";

fn sample_bound(ms: u64) -> String {
    // Raw timestamps use 19-digit decimal text and SQLite's signed integer
    // arithmetic. Clamp farther dates to the exclusive upper bound.
    let ns = ms.saturating_mul(1_000_000).min(i64::MAX as u64 + 1);
    format!("{ns:019}")
}

fn read_buckets(
    connection: &Connection,
    query: &TrendQuery,
    start: u64,
    end: u64,
) -> JobResult<HashMap<u64, Row>> {
    let mut statement = connection.prepare(BUCKETS_SQL)?;
    let rows = statement.query_map(
        params![
            query.range.granularity().as_str(),
            query.range.bucket_ms() as i64,
            sample_bound(start),
            sample_bound(end),
            start as i64,
            end as i64
        ],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<f64>>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, i64>(4)?,
            ))
        },
    )?;
    let unsigned = |v: i64| u64::try_from(v).map_err(|_| JobError::StorageFailure);
    let mut buckets = HashMap::new();
    for row in rows {
        let (start_ms, cpu, rss, written, jobs) = row?;
        if cpu.is_some_and(|cpu| !cpu.is_finite() || cpu < 0.0) {
            return Err(JobError::StorageFailure);
        }
        buckets.insert(
            unsigned(start_ms)?,
            (
                cpu,
                rss.map(unsigned).transpose()?,
                written.map(unsigned).transpose()?,
                unsigned(jobs)?,
            ),
        );
    }
    Ok(buckets)
}

pub fn read(connection: &Connection, query: &TrendQuery) -> JobResult<TrendResult> {
    let (start_ms, end_ms) = query.window().ok_or(JobError::InvalidRequest)?;
    let mut rows = read_buckets(connection, query, start_ms, end_ms)?;
    Ok(TrendResult {
        schema_version: SCHEMA_VERSION,
        query: *query,
        granularity: query.range.granularity(),
        bucket_ms: query.range.bucket_ms(),
        start_ms,
        end_ms,
        buckets: query
            .bucket_starts()
            .into_iter()
            .map(|start_ms| match rows.remove(&start_ms) {
                Some((cpu, rss, written, jobs)) => TrendBucket {
                    start_ms,
                    cpu_core_seconds: cpu,
                    peak_rss_bytes: rss,
                    disk_write_bytes: written,
                    job_count: Some(jobs),
                },
                None => TrendBucket {
                    start_ms,
                    cpu_core_seconds: None,
                    peak_rss_bytes: None,
                    disk_write_bytes: None,
                    job_count: None,
                },
            })
            .collect(),
    })
}

#[cfg(test)]
#[path = "rollup_trend/tests.rs"]
mod tests;
