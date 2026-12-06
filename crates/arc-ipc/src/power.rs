//! Phase 5 seam (contract, frozen; Lane C fills the daemon side): the
//! `power.state` typed read (NFR-028; SRS L2452).
//!
//! The daemon samples the host's power state on its existing sampler
//! cadence and answers [`OPERATION_POWER_STATE`] with one [`PowerState`].
//! Missing hardware or an API the OS does not offer is `unsupported` (or an
//! absent `battery_percent`), never `0`. [`PowerState::reasons`] is the one
//! mapping from a sample to the stable [`PowerReason`] vocabulary that the
//! learning module records (`power_reason`, migration 0022) and that
//! `arcctl meter` and the desktop show. The request payload is empty.
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const OPERATION_POWER_STATE: &str = "power.state";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_RESULT_BYTES: usize = 1024;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Where the host draws power from; `unsupported` when the OS does not say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    Ac,
    Battery,
    Unsupported,
}

/// The OS Low Power Mode; `unsupported` where the OS has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum LowPowerMode {
    On,
    Off,
    Unsupported,
}

/// The OS thermal pressure level; `unsupported` when it cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ThermalPressure {
    Nominal,
    Moderate,
    Serious,
    Critical,
    Unsupported,
}

/// Why the Safety Envelope holds learned growth and exploration (SRS §11.6,
/// NFR-028). Stored verbatim as `power_reason` (migration 0022).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PowerReason {
    OnBattery,
    LowPowerMode,
    ThermalSerious,
}

impl PowerReason {
    pub const ALL: [Self; 3] = [Self::OnBattery, Self::LowPowerMode, Self::ThermalSerious];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OnBattery => "on_battery",
            Self::LowPowerMode => "low_power_mode",
            Self::ThermalSerious => "thermal_serious",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reason| reason.as_str() == text)
    }
}

/// One power sample.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PowerState {
    pub schema_version: u32,
    pub source: PowerSource,
    /// The internal battery's charge, 0..=100; absent when the host has no
    /// battery or the level cannot be read. Never `0` for "no battery".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery_percent: Option<u8>,
    pub low_power_mode: LowPowerMode,
    pub thermal_pressure: ThermalPressure,
    /// Wall-clock milliseconds of the sample.
    #[cfg_attr(test, ts(type = "number"))]
    pub sampled_at_ms: u64,
}

impl PowerState {
    pub fn is_valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && self.battery_percent.is_none_or(|percent| percent <= 100)
            && !(self.source == PowerSource::Unsupported && self.battery_percent.is_some())
            && self.sampled_at_ms <= MAX_SAFE_INTEGER
    }

    /// The reasons this sample holds learned growth, in [`PowerReason::ALL`]
    /// order: on battery, Low Power Mode on, thermal pressure serious or
    /// critical. Empty on AC with nominal or moderate pressure, and for
    /// every `unsupported` reading.
    pub fn reasons(&self) -> Vec<PowerReason> {
        let mut reasons = Vec::new();
        if self.source == PowerSource::Battery {
            reasons.push(PowerReason::OnBattery);
        }
        if self.low_power_mode == LowPowerMode::On {
            reasons.push(PowerReason::LowPowerMode);
        }
        if matches!(
            self.thermal_pressure,
            ThermalPressure::Serious | ThermalPressure::Critical
        ) {
            reasons.push(PowerReason::ThermalSerious);
        }
        reasons
    }
}

/// The request carries no payload.
pub fn decode_request(payload: &Value) -> Result<(), &'static str> {
    match payload {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(ERROR_INVALID_REQUEST),
    }
}

pub fn decode_result(value: &Value) -> Result<PowerState, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_RESULT_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let state = PowerState::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    state
        .is_valid()
        .then_some(state)
        .ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_missing_battery_is_absent_never_zero_and_reasons_follow_the_sample() {
        let ac = json!({"schema_version": 1, "source": "ac", "low_power_mode": "off",
                        "thermal_pressure": "nominal", "sampled_at_ms": 5});
        let state = decode_result(&ac).unwrap();
        assert_eq!(state.battery_percent, None);
        assert_eq!(serde_json::to_value(&state).unwrap(), ac);
        assert!(state.reasons().is_empty());
        let held = json!({"schema_version": 1, "source": "battery", "battery_percent": 40,
                          "low_power_mode": "on", "thermal_pressure": "critical",
                          "sampled_at_ms": 5});
        assert_eq!(decode_result(&held).unwrap().reasons(), PowerReason::ALL);
        let unsupported = json!({"schema_version": 1, "source": "unsupported",
                                 "battery_percent": 0, "low_power_mode": "unsupported",
                                 "thermal_pressure": "unsupported", "sampled_at_ms": 5});
        assert!(decode_result(&unsupported).is_err());
        let over = json!({"schema_version": 1, "source": "battery", "battery_percent": 101,
                          "low_power_mode": "off", "thermal_pressure": "nominal",
                          "sampled_at_ms": 5});
        assert!(decode_result(&over).is_err());
        assert_eq!(decode_request(&json!({})), Ok(()));
        assert!(decode_request(&json!({"x": 1})).is_err());
        for reason in PowerReason::ALL {
            assert_eq!(PowerReason::parse(reason.as_str()), Some(reason));
            assert_eq!(json!(reason), json!(reason.as_str()));
        }
    }
}
