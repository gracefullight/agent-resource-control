//! Lane C (task-2c): `arcctl meter trend --range hour|day|week|month
//! [--end-ms <UNIX_MS>] [--json]` over the daemon's `meter.trend` read
//! (MTR-011; buckets frozen in `arc_ipc::meter::trend`). `--json` prints the
//! validated reply; text prints one line per bucket, where a bucket without
//! data reads `no data` and an unknown value `unknown`, never 0.
use arc_ipc::meter::trend::{
    decode_result, TrendBucket, TrendQuery, TrendRange, TrendResult, OPERATION_METER_TREND,
};
use serde_json::json;
use std::path::Path;

const INVALID: &str = "INVALID_REQUEST\nUse arcctl meter trend --range hour|day|week|month [--end-ms <UNIX_MS>] --json.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Range {
    Hour,
    Day,
    Week,
    Month,
}

impl From<Range> for TrendRange {
    fn from(range: Range) -> Self {
        match range {
            Range::Hour => Self::Hour,
            Range::Day => Self::Day,
            Range::Week => Self::Week,
            Range::Month => Self::Month,
        }
    }
}

pub(super) fn run(
    socket: &Path,
    range: Range,
    end_ms: Option<u64>,
    json: bool,
) -> Result<(), String> {
    let end_ms = match end_ms {
        Some(end) => end,
        None => arc_ipc::locality::now_ms().ok_or_else(|| INVALID.to_owned())?,
    };
    let query = TrendQuery {
        range: range.into(),
        end_ms,
    };
    if !query.is_valid() {
        return Err(INVALID.to_owned());
    }
    let value = crate::sweep::exchange(
        socket,
        OPERATION_METER_TREND,
        json!(query),
        crate::sweep::READ,
    )?;
    let reply = decode_result(&value, &query).map_err(|_| crate::IPC_ERROR.to_owned())?;
    if json {
        println!("{}", json!(reply));
    } else {
        let paused = super::measurement::paused_line(socket).unwrap_or_default();
        print!("{paused}{}", text(&reply));
    }
    Ok(())
}

fn value(v: Option<u64>) -> String {
    v.map_or_else(|| "unknown".to_owned(), |v| v.to_string())
}

fn line(bucket: &TrendBucket) -> String {
    let Some(jobs) = bucket.job_count else {
        return format!("{}  no data", bucket.start_ms);
    };
    let cpu = bucket
        .cpu_core_seconds
        .map_or_else(|| "unknown".to_owned(), |cpu| format!("{cpu:.3}"));
    format!(
        "{}  jobs {jobs}  cpu_core_seconds {cpu}  peak_rss_bytes {}  disk_write_bytes {}",
        bucket.start_ms,
        value(bucket.peak_rss_bytes),
        value(bucket.disk_write_bytes),
    )
}

/// Bucket starts are UTC Unix milliseconds, oldest first.
fn text(reply: &TrendResult) -> String {
    let mut out = format!(
        "Trend {:?}: {} {} buckets of {} ms, Unix ms {}..{} (UTC)\n",
        reply.query.range,
        reply.buckets.len(),
        reply.granularity.as_str(),
        reply.bucket_ms,
        reply.start_ms,
        reply.end_ms,
    );
    for bucket in &reply.buckets {
        out.push_str(&line(bucket));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_shows_gaps_as_no_data_and_unknown_values_as_unknown() {
        let query = TrendQuery {
            range: TrendRange::Week,
            end_ms: 1_800_000_000_000,
        };
        let mut buckets: Vec<TrendBucket> = query
            .bucket_starts()
            .into_iter()
            .map(|start_ms| TrendBucket {
                start_ms,
                cpu_core_seconds: None,
                peak_rss_bytes: None,
                disk_write_bytes: None,
                job_count: None,
            })
            .collect();
        buckets[1].job_count = Some(2);
        buckets[1].cpu_core_seconds = Some(1.5);
        let (start_ms, end_ms) = query.window().unwrap();
        let reply = TrendResult {
            schema_version: 1,
            query,
            granularity: query.range.granularity(),
            bucket_ms: query.range.bucket_ms(),
            start_ms,
            end_ms,
            buckets,
        };
        let out = text(&reply);
        assert_eq!(out.lines().count(), 8);
        assert_eq!(out.matches("no data").count(), 6);
        assert!(out.contains(
            "jobs 2  cpu_core_seconds 1.500  peak_rss_bytes unknown  disk_write_bytes unknown"
        ));
        assert!(!out.contains(" 0 "));
    }
}
