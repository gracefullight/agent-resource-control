//! Phase 5 seam (contract, frozen; Lane A writes the state file): the
//! `setup.status` typed read (R-019, DEC-023; SRS L3400, §7.1 L598-L609).
//!
//! Mechanism (frozen): `arcctl setup install|uninstall` is the only writer
//! of the ARC-owned state file [`arc_core::setup_state_path`]
//! (`setup-state.json` beside the ARC database). [`read_status`] is the one
//! reader: `arcctl setup status` and `arcctl status --json` call it
//! directly, so they answer with no daemon running; the daemon answers
//! [`OPERATION_SETUP_STATUS`] with the same function's result for the
//! desktop bridge. A missing file is [`SetupMode::NotInstalled`]. The
//! request payload is empty.
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};

pub mod login_items;
use serde_json::Value;
use std::{fs, io, io::Read, path::Path};

pub const OPERATION_SETUP_STATUS: &str = "setup.status";
pub const SCHEMA_VERSION: u32 = 1;
/// The bound of the state file and of the reply.
pub const MAX_STATUS_BYTES: usize = 2048;
/// The one recovery command a reduced install prints (R-019).
pub const RECOVERY_COMMAND: &str = "arcctl setup install --yes";
/// The ARC-owned state file name, beside the ARC database.
pub const STATE_FILE_NAME: &str = "setup-state.json";

/// How ARC is installed for this account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SetupMode {
    NotInstalled,
    Full,
    LeastPrivilege,
}

/// A capability a least-privilege install does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ReducedCapability {
    /// No user LaunchAgent: ARC starts only when the user starts it.
    LoginService,
}

/// Why the install is reduced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum LeastPrivilegeReason {
    /// The user passed `--no-login-service`.
    Flag,
    /// `launchctl bootstrap gui/<uid>` refused the LaunchAgent.
    LaunchctlRefused,
}

/// The state file's content and the `setup.status` reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SetupStatus {
    pub schema_version: u32,
    pub mode: SetupMode,
    /// Empty unless `mode` is `least_privilege`.
    pub reduced: Vec<ReducedCapability>,
    /// Present only when `mode` is `least_privilege`.
    pub reason: Option<LeastPrivilegeReason>,
    /// [`RECOVERY_COMMAND`] only when `mode` is `least_privilege`.
    pub recovery_command: Option<String>,
}

impl SetupStatus {
    /// The status of an account where ARC is not installed.
    pub fn not_installed() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            mode: SetupMode::NotInstalled,
            reduced: Vec::new(),
            reason: None,
            recovery_command: None,
        }
    }

    pub fn is_valid(&self) -> bool {
        let unique = self
            .reduced
            .iter()
            .enumerate()
            .all(|(i, r)| !self.reduced[..i].contains(r));
        self.schema_version == SCHEMA_VERSION
            && unique
            && match self.mode {
                SetupMode::LeastPrivilege => {
                    !self.reduced.is_empty()
                        && self.reason.is_some()
                        && self.recovery_command.as_deref() == Some(RECOVERY_COMMAND)
                }
                SetupMode::Full | SetupMode::NotInstalled => {
                    self.reduced.is_empty()
                        && self.reason.is_none()
                        && self.recovery_command.is_none()
                }
            }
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

pub fn decode_result(value: &Value) -> Result<SetupStatus, &'static str> {
    if !value.is_object() || value.to_string().len() > MAX_STATUS_BYTES {
        return Err(ERROR_INVALID_REQUEST);
    }
    let status = SetupStatus::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)?;
    status
        .is_valid()
        .then_some(status)
        .ok_or(ERROR_INVALID_REQUEST)
}

/// Read the state file at `path`: a missing file is
/// [`SetupStatus::not_installed`]; a symlink, an oversized or invalid file
/// is an error (`InvalidData`), never a guessed mode.
pub fn read_status(path: &Path) -> io::Result<SetupStatus> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(SetupStatus::not_installed())
        }
        Err(error) => return Err(error),
    };
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid ARC setup state file");
    if !metadata.is_file() || metadata.len() > MAX_STATUS_BYTES as u64 {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)?
        .take(MAX_STATUS_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    decode_result(&value).map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn modes_carry_exactly_their_fields_and_a_missing_file_is_not_installed() {
        let reduced = json!({"schema_version": 1, "mode": "least_privilege",
            "reduced": ["login_service"], "reason": "launchctl_refused",
            "recovery_command": RECOVERY_COMMAND});
        assert_eq!(
            serde_json::to_value(decode_result(&reduced).unwrap()).unwrap(),
            reduced
        );
        let mut no_reason = reduced.clone();
        no_reason["reason"] = Value::Null;
        assert!(decode_result(&no_reason).is_err());
        let full = json!({"schema_version": 1, "mode": "full", "reduced": [],
            "reason": null, "recovery_command": null});
        assert_eq!(decode_result(&full).unwrap().mode, SetupMode::Full);
        let mut full_reduced = full.clone();
        full_reduced["reduced"] = json!(["login_service"]);
        assert!(decode_result(&full_reduced).is_err());

        let root = std::env::temp_dir().join(format!("arc-setup-status-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join(STATE_FILE_NAME);
        assert_eq!(read_status(&path).unwrap(), SetupStatus::not_installed());
        fs::write(&path, reduced.to_string()).unwrap();
        assert_eq!(read_status(&path).unwrap().mode, SetupMode::LeastPrivilege);
        fs::write(&path, b"{").unwrap();
        assert_eq!(
            read_status(&path).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
