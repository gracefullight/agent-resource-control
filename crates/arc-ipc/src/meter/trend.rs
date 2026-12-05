//! Meter trend read (Phase 4 contract, wave 1; MTR-011, SRS 15.8): Hour,
//! Day, Week and Month buckets computed at read time from the existing
//! `resource_rollups` (minute, hour and day granularities; migration 0009).
//! No new rollup granularity exists. Lane C owns the read itself
//! (`arc_storage::rollup_trend`) and the desktop chart.
//!
//! Frozen buckets, all UTC-aligned (epoch multiples of the bucket width):
//! Hour = 60 minute buckets, Day = 24 hour buckets, Week = 7 day buckets,
//! Month = 30 day buckets. The window ends at `end_ms` rounded up to the
//! next bucket boundary and holds exactly that many buckets. A bucket with no
//! rollup row is `null` values ("no data"), never 0.
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const CAPABILITY: &str = "meter.trend.v1";
pub const OPERATION_METER_TREND: &str = "meter.trend";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_TREND_BYTES: usize = 65_536;

const MINUTE_MS: u64 = 60_000;
const HOUR_MS: u64 = 60 * MINUTE_MS;
const DAY_MS: u64 = 24 * HOUR_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrendRange {
    Hour,
    Day,
    Week,
    Month,
}

/// The stored rollup granularity a range reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Granularity {
    Minute,
    Hour,
    Day,
}

impl Granularity {
    /// `resource_rollups.granularity`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::Day => "day",
        }
    }
}

impl TrendRange {
    pub const ALL: [Self; 4] = [Self::Hour, Self::Day, Self::Week, Self::Month];

    pub const fn granularity(self) -> Granularity {
        match self {
            Self::Hour => Granularity::Minute,
            Self::Day => Granularity::Hour,
            Self::Week | Self::Month => Granularity::Day,
        }
    }
    pub const fn bucket_ms(self) -> u64 {
        match self.granularity() {
            Granularity::Minute => MINUTE_MS,
            Granularity::Hour => HOUR_MS,
            Granularity::Day => DAY_MS,
        }
    }
    pub const fn bucket_count(self) -> u64 {
        match self {
            Self::Hour => 60,
            Self::Day => 24,
            Self::Week => 7,
            Self::Month => 30,
        }
    }
}

/// `end_ms` is explicit on every request (Unix milliseconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrendQuery {
    pub range: TrendRange,
    pub end_ms: u64,
}

impl TrendQuery {
    pub fn is_valid(&self) -> bool {
        self.window().is_some()
    }
    /// `(start_ms, end_ms)` of the aligned window: `end_ms` rounded up to a
    /// bucket boundary, minus `bucket_count` buckets.
    pub fn window(&self) -> Option<(u64, u64)> {
        let width = self.range.bucket_ms();
        let end = self.end_ms.checked_next_multiple_of(width)?;
        let start = end.checked_sub(width * self.range.bucket_count())?;
        (end <= crate::jobs::MAX_TIMESTAMP).then_some((start, end))
    }
    /// Every bucket start of the window, oldest first.
    pub fn bucket_starts(&self) -> Vec<u64> {
        let Some((start, _)) = self.window() else {
            return Vec::new();
        };
        let width = self.range.bucket_ms();
        (0..self.range.bucket_count())
            .map(|i| start + i * width)
            .collect()
    }
}

/// One bucket. Every value is `null` when no rollup row exists for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrendBucket {
    pub start_ms: u64,
    pub cpu_core_seconds: Option<f64>,
    pub peak_rss_bytes: Option<u64>,
    pub disk_write_bytes: Option<u64>,
    pub job_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrendResult {
    pub schema_version: u32,
    pub query: TrendQuery,
    pub granularity: Granularity,
    pub bucket_ms: u64,
    pub start_ms: u64,
    pub end_ms: u64,
    pub buckets: Vec<TrendBucket>,
}

pub fn decode_query(payload: &Value) -> Result<TrendQuery, &'static str> {
    if !payload.is_object() || payload.to_string().len() > 512 {
        return Err(ERROR_INVALID_REQUEST);
    }
    let query = TrendQuery::deserialize(payload).map_err(|_| ERROR_INVALID_REQUEST)?;
    query
        .is_valid()
        .then_some(query)
        .ok_or(ERROR_INVALID_REQUEST)
}

/// A reply is valid only for its query: the frozen window, granularity and
/// exactly one bucket per bucket start, in order.
pub fn decode_result(value: &Value, query: &TrendQuery) -> Result<TrendResult, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_TREND_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = TrendResult::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    let starts: Vec<u64> = reply.buckets.iter().map(|b| b.start_ms).collect();
    let valid = reply.schema_version == SCHEMA_VERSION
        && reply.query == *query
        && reply.granularity == query.range.granularity()
        && reply.bucket_ms == query.range.bucket_ms()
        && query.window() == Some((reply.start_ms, reply.end_ms))
        && starts == query.bucket_starts()
        && reply
            .buckets
            .iter()
            .all(|b| b.cpu_core_seconds.is_none_or(|v| v.is_finite() && v >= 0.0));
    valid.then_some(reply).ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_four_ranges_have_their_frozen_utc_aligned_buckets() {
        let end = 1_700_000_000_123; // not aligned
        for (range, granularity, count, width) in [
            (TrendRange::Hour, "minute", 60, MINUTE_MS),
            (TrendRange::Day, "hour", 24, HOUR_MS),
            (TrendRange::Week, "day", 7, DAY_MS),
            (TrendRange::Month, "day", 30, DAY_MS),
        ] {
            let query = TrendQuery { range, end_ms: end };
            let (start, stop) = query.window().unwrap();
            assert_eq!(stop % width, 0);
            assert!(stop >= end && stop - end < width);
            assert_eq!(stop - start, count * width);
            let starts = query.bucket_starts();
            assert_eq!(starts.len() as u64, count);
            assert!(starts.iter().all(|s| s % width == 0));
            assert_eq!(range.granularity().as_str(), granularity);
            assert_eq!(decode_query(&json!(query)), Ok(query));
        }
        assert!(decode_query(&json!({"range": "year", "end_ms": 1})).is_err());
        assert!(decode_query(&json!({"range": "hour", "end_ms": 1, "x": 1})).is_err());
        assert!(decode_query(&json!({"range": "hour", "end_ms": 1})).is_err());
    }

    #[test]
    fn a_reply_must_match_its_query_window_and_buckets() {
        let query = TrendQuery {
            range: TrendRange::Week,
            end_ms: 30 * DAY_MS,
        };
        let (start_ms, end_ms) = query.window().unwrap();
        let buckets: Vec<TrendBucket> = query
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
        let mut reply = TrendResult {
            schema_version: SCHEMA_VERSION,
            query,
            granularity: Granularity::Day,
            bucket_ms: DAY_MS,
            start_ms,
            end_ms,
            buckets,
        };
        assert!(decode_result(&json!(reply), &query).is_ok());
        reply.buckets.pop();
        assert!(decode_result(&json!(reply), &query).is_err());
    }
}
