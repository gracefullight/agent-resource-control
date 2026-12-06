//! Phase 5 seam (contract, frozen; Lane C fills the daemon side): the
//! `daemon.capabilities` typed read (ADR-012; SRS L324, §6 L582-L586,
//! §18.2 L2468-L2472).
//!
//! The daemon advertises, per platform, which resource controls it can
//! enforce. Each control is `supported`, `partial` or `unsupported`; a hard
//! limit is never advertised unless the platform enforces it, and a client
//! shows `unsupported`, never `0%`. The request payload is empty.
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const OPERATION_CAPABILITIES: &str = "daemon.capabilities";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_RESULT_BYTES: usize = 1024;

/// The operating system the daemon runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Macos,
    Linux,
    Windows,
    Other,
}

impl Platform {
    /// The platform this binary was built for.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Other
        }
    }
}

/// How far the daemon can enforce one resource control on this platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CapabilityState {
    Supported,
    Partial,
    Unsupported,
}

/// The four ADR-012 resource controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ResourceControl {
    /// An OS-enforced memory cap on a job (SRS L585).
    pub hard_ram_limit: CapabilityState,
    /// An OS-enforced cap on a job's whole process group (SRS L584).
    pub hard_process_group_limit: CapabilityState,
    /// Stopping a job's process group after an identity re-check (SRS L584).
    pub process_group_control: CapabilityState,
    /// Admission and priority control (SRS L2470).
    pub admission_priority_control: CapabilityState,
}

/// The `daemon.capabilities` reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DaemonCapabilities {
    pub schema_version: u32,
    pub platform: Platform,
    pub resource_control: ResourceControl,
}

impl DaemonCapabilities {
    pub fn is_valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            // A hard limit is either enforced or not: never "partially" hard.
            && self.resource_control.hard_ram_limit != CapabilityState::Partial
            && self.resource_control.hard_process_group_limit != CapabilityState::Partial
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

pub fn decode_result(value: &Value) -> Result<DaemonCapabilities, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_RESULT_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let reply = DaemonCapabilities::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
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
    fn the_reply_names_every_control_and_never_a_partial_hard_limit() {
        let reply = json!({"schema_version": 1, "platform": "macos", "resource_control": {
            "hard_ram_limit": "unsupported", "hard_process_group_limit": "unsupported",
            "process_group_control": "partial", "admission_priority_control": "supported"}});
        let decoded = decode_result(&reply).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), reply);
        let mut partial = reply.clone();
        partial["resource_control"]["hard_ram_limit"] = json!("partial");
        assert!(decode_result(&partial).is_err());
        let mut percent = reply.clone();
        percent["resource_control"]["hard_ram_limit"] = json!(0);
        assert!(decode_result(&percent).is_err());
        let mut missing = reply;
        missing["resource_control"]
            .as_object_mut()
            .unwrap()
            .remove("admission_priority_control");
        assert!(decode_result(&missing).is_err());
        assert_eq!(decode_request(&Value::Null), Ok(()));
    }
}
