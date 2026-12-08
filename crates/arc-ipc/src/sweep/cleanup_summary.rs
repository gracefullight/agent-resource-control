//! `sweep.cleanup_summary` (switch-catalogue contract; SRS 15.4 L2120 "GC
//! 성공: 조용히 Counter 업데이트; 알림 ON인 경우 요약 표시", SRS 15.5
//! `notifications.cleanup`): the stored, deduplicated cleanup summaries,
//! newest first. The storage read is `arc_storage::cleanup_summary::read`;
//! switch-catalogue Lane C records summaries.
//!
//! Frozen: the request is `null` or `{}`. `enabled` is
//! `notifications.cleanup` as committed at the read; with the switch OFF no
//! summary is recorded, but earlier summaries stay readable. One summary is
//! one GC pass with at least one VERIFIED delete: a count per kind (each
//! positive, kinds in `SweepKind::ALL` order) and the reclaimed bytes with
//! their basis (measured, or a labelled estimate). At most
//! [`MAX_SUMMARIES`] summaries.
use super::SweepKind;
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const OPERATION_CLEANUP_SUMMARY: &str = "sweep.cleanup_summary";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_SUMMARIES: usize = 20;
pub const MAX_SUMMARY_BYTES: usize = 16384;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Whether `reclaimed_bytes` was measured or is a labelled estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BytesBasis {
    Measured,
    Estimate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindCount {
    pub kind: SweepKind,
    /// Verified deletes of this kind in the pass; always at least 1.
    pub deleted: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CleanupSummary {
    pub id: u64,
    pub recorded_at_ms: u64,
    pub counts: Vec<KindCount>,
    pub reclaimed_bytes: u64,
    pub bytes_basis: BytesBasis,
}

impl CleanupSummary {
    pub fn is_valid(&self) -> bool {
        let order = |kind: SweepKind| SweepKind::ALL.iter().position(|k| *k == kind);
        (1..=MAX_SAFE_INTEGER).contains(&self.id)
            && self.recorded_at_ms <= MAX_SAFE_INTEGER
            && self.reclaimed_bytes <= MAX_SAFE_INTEGER
            && !self.counts.is_empty()
            && self
                .counts
                .iter()
                .all(|c| (1..=MAX_SAFE_INTEGER).contains(&c.deleted))
            && self
                .counts
                .windows(2)
                .all(|pair| order(pair[0].kind) < order(pair[1].kind))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CleanupSummaries {
    pub schema_version: u32,
    /// `notifications.cleanup` as committed at this read.
    pub enabled: bool,
    pub summaries: Vec<CleanupSummary>,
}

impl CleanupSummaries {
    /// Bounded, valid and ordered newest first (by record time, then id).
    pub fn is_valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && self.summaries.len() <= MAX_SUMMARIES
            && self.summaries.iter().all(CleanupSummary::is_valid)
            && self.summaries.windows(2).all(|pair| {
                (pair[0].recorded_at_ms, pair[0].id) > (pair[1].recorded_at_ms, pair[1].id)
            })
    }
}

pub fn decode_request(payload: &Value) -> Result<(), &'static str> {
    match payload {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(ERROR_INVALID_REQUEST),
    }
}

pub fn decode_result(value: &Value) -> Result<CleanupSummaries, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_SUMMARY_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = CleanupSummaries::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    reply
        .is_valid()
        .then_some(reply)
        .ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_request_is_empty_and_a_reply_is_bounded_valid_and_newest_first() {
        assert_eq!(decode_request(&Value::Null), Ok(()));
        assert_eq!(decode_request(&json!({})), Ok(()));
        assert!(decode_request(&json!({"limit": 5})).is_err());
        let empty = json!({"schema_version": 1, "enabled": true, "summaries": []});
        assert_eq!(decode_result(&empty).unwrap().summaries, []);
        let summary = |id: u64, at: u64| {
            json!({"id": id, "recorded_at_ms": at,
                   "counts": [{"kind": "browser", "deleted": 2}, {"kind": "cache", "deleted": 1}],
                   "reclaimed_bytes": 4096, "bytes_basis": "estimate"})
        };
        let ordered = json!({"schema_version": 1, "enabled": false,
                             "summaries": [summary(2, 20), summary(1, 10)]});
        assert_eq!(decode_result(&ordered).unwrap().summaries.len(), 2);
        let reversed = json!({"schema_version": 1, "enabled": true,
                              "summaries": [summary(1, 10), summary(2, 20)]});
        assert!(decode_result(&reversed).is_err());
        for counts in [
            json!([]),
            json!([{"kind": "browser", "deleted": 0}]),
            json!([{"kind": "cache", "deleted": 1}, {"kind": "browser", "deleted": 1}]),
            json!([{"kind": "browser", "deleted": 1}, {"kind": "browser", "deleted": 1}]),
        ] {
            let mut bad = summary(1, 10);
            bad["counts"] = counts;
            let reply = json!({"schema_version": 1, "enabled": true, "summaries": [bad]});
            assert!(decode_result(&reply).is_err(), "{reply}");
        }
        let mut basis = summary(1, 10);
        basis["bytes_basis"] = json!("guess");
        assert!(decode_result(
            &json!({"schema_version": 1, "enabled": true, "summaries": [basis]})
        )
        .is_err());
    }
}
