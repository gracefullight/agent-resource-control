//! `meter.pressure_alerts` (Phase 4 traffic-polish contract;
//! `notifications.critical_pressure`, SRS 15.5 L2154): the stored,
//! deduplicated pressure alerts, newest first. The storage read is
//! `arc_storage::pressure_alerts::read`; Lane C (task-4) records alerts.
//!
//! Frozen: the request is `null` or `{}`. `enabled` is the switch as
//! committed at the read; with the switch OFF no alert is recorded, but
//! earlier alerts stay readable. At most [`MAX_ALERTS`] alerts.
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const OPERATION_PRESSURE_ALERTS: &str = "meter.pressure_alerts";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_ALERTS: usize = 50;
pub const MAX_ALERTS_BYTES: usize = 16384;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertResource {
    Memory,
    Disk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertLevel {
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PressureAlert {
    pub id: u64,
    pub resource: AlertResource,
    pub level: AlertLevel,
    pub transition_at_ms: u64,
    /// When pressure left Critical; `null` while it is still Critical or unknown.
    pub cleared_at_ms: Option<u64>,
}

impl PressureAlert {
    pub fn is_valid(&self) -> bool {
        (1..=MAX_SAFE_INTEGER).contains(&self.id)
            && self.transition_at_ms <= MAX_SAFE_INTEGER
            && self
                .cleared_at_ms
                .is_none_or(|at| (self.transition_at_ms..=MAX_SAFE_INTEGER).contains(&at))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PressureAlerts {
    pub schema_version: u32,
    /// `notifications.critical_pressure` as committed at this read.
    pub enabled: bool,
    pub alerts: Vec<PressureAlert>,
}

impl PressureAlerts {
    /// Bounded, valid and ordered newest first (by transition, then id).
    pub fn is_valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && self.alerts.len() <= MAX_ALERTS
            && self.alerts.iter().all(PressureAlert::is_valid)
            && self.alerts.windows(2).all(|pair| {
                (pair[0].transition_at_ms, pair[0].id) > (pair[1].transition_at_ms, pair[1].id)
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

pub fn decode_result(value: &Value) -> Result<PressureAlerts, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_ALERTS_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = PressureAlerts::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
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
        let empty = json!({"schema_version": 1, "enabled": true, "alerts": []});
        assert_eq!(decode_result(&empty).unwrap().alerts, []);
        let alert = |id: u64, at: u64| {
            json!({"id": id, "resource": "memory", "level": "critical",
                   "transition_at_ms": at, "cleared_at_ms": null})
        };
        let ordered = json!({"schema_version": 1, "enabled": false,
                             "alerts": [alert(2, 20), alert(1, 10)]});
        assert_eq!(decode_result(&ordered).unwrap().alerts.len(), 2);
        let reversed = json!({"schema_version": 1, "enabled": true,
                              "alerts": [alert(1, 10), alert(2, 20)]});
        assert!(decode_result(&reversed).is_err());
        let cleared_early = json!({"schema_version": 1, "enabled": true, "alerts": [
            {"id": 1, "resource": "disk", "level": "critical",
             "transition_at_ms": 10, "cleared_at_ms": 9}]});
        assert!(decode_result(&cleared_early).is_err());
        let warning = json!({"schema_version": 1, "enabled": true, "alerts": [
            {"id": 1, "resource": "memory", "level": "warning",
             "transition_at_ms": 10, "cleared_at_ms": null}]});
        assert!(decode_result(&warning).is_err());
    }
}
