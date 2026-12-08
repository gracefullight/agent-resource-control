//! `meter.measurement` (switch-catalogue contract; SRS 15.5 L2126
//! `meter.enabled`, SRS 15.8 "Unknown/Not supported ... 0으로 속이지 않는다"):
//! whether usage measurement is recording or paused. Typed Meter reads,
//! `arcctl meter` JSON and the desktop Meter view use it to report
//! "measurement paused" instead of zero (switch-catalogue Lane B).
//!
//! Frozen: the request is `null` or `{}`. `enabled` is `meter.enabled` as
//! committed at the read; `paused_since_ms` is the commit time of the OFF
//! change while it is OFF, and `null` while it is ON.
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const OPERATION_METER_MEASUREMENT: &str = "meter.measurement";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_MEASUREMENT_BYTES: usize = 512;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeterMeasurement {
    pub schema_version: u32,
    /// `meter.enabled` as committed at this read.
    pub enabled: bool,
    /// When measurement was paused; `null` while measuring.
    pub paused_since_ms: Option<u64>,
}

impl MeterMeasurement {
    /// The state of a committed `meter.enabled` switch: its commit time is
    /// the pause time while it is OFF.
    pub fn of_switch(enabled: bool, updated_at_ms: Option<u64>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled,
            paused_since_ms: if enabled { None } else { updated_at_ms },
        }
    }

    pub fn is_valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && match self.paused_since_ms {
                None => self.enabled,
                Some(at) => !self.enabled && at <= MAX_SAFE_INTEGER,
            }
    }
}

pub fn decode_request(payload: &Value) -> Result<(), &'static str> {
    match payload {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(ERROR_INVALID_REQUEST),
    }
}

pub fn decode_result(value: &Value) -> Result<MeterMeasurement, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_MEASUREMENT_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = MeterMeasurement::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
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
    fn paused_carries_its_time_and_measuring_carries_none() {
        assert_eq!(decode_request(&json!({})), Ok(()));
        assert!(decode_request(&json!({"x": 1})).is_err());
        let on = json!({"schema_version": 1, "enabled": true, "paused_since_ms": null});
        assert!(decode_result(&on).unwrap().enabled);
        let off = json!({"schema_version": 1, "enabled": false, "paused_since_ms": 5});
        assert_eq!(decode_result(&off).unwrap().paused_since_ms, Some(5));
        for bad in [
            json!({"schema_version": 1, "enabled": true, "paused_since_ms": 5}),
            json!({"schema_version": 1, "enabled": false, "paused_since_ms": null}),
            json!({"schema_version": 2, "enabled": true, "paused_since_ms": null}),
        ] {
            assert!(decode_result(&bad).is_err(), "{bad}");
        }
        assert_eq!(
            MeterMeasurement::of_switch(false, Some(9)),
            MeterMeasurement {
                schema_version: 1,
                enabled: false,
                paused_since_ms: Some(9)
            }
        );
        assert!(MeterMeasurement::of_switch(true, Some(9))
            .paused_since_ms
            .is_none());
    }
}
