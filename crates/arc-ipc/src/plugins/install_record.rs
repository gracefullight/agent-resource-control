//! Install trust review and its record `plugins.install.v1` (R-016 item 2;
//! SRS §13.4 L1752 Path Validation, §14.4 L1996 `adapter_installations`).
//!
//! Lane C owns this module. `arcctl hooks install` reviews the arcctl binary
//! it will register and the target settings path before any write; the
//! result is sent once with [`OPERATION_RECORD`] and the daemon's single
//! writer stores it in `adapter_installations` (migration 0013). An
//! unreachable daemon does not stop an install that passed review; the
//! notice then says the review was not recorded. Constants and decoding
//! alone never advertise or enable a daemon route.
use super::VendorId;
use serde::{Deserialize, Serialize};

pub const CAPABILITY: &str = "plugins.install.v1";
pub const OPERATION_RECORD: &str = "plugins.install.v1.record";
/// Held beside the socket for the daemon lifetime once Lane C advertises it.
pub const ADVERTISEMENT: &str = ".plugins-install-v1";
/// Largest accepted record payload, in bytes (four 4 KiB paths and a digest).
pub const MAX_RECORD_BYTES: usize = 16 * 1024 + 512;

/// `adapter_installations.scope`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallScope {
    User,
    Workspace,
}

/// `adapter_installations.outcome`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallOutcome {
    Passed,
    Refused,
}

/// One trust-review check; `adapter_installations.failed_check` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustCheck {
    /// The binary to register canonicalizes to an absolute path.
    BinaryCanonicalPath,
    /// The canonical target is a regular file.
    BinaryRegularFile,
    /// It is owned by the current user or root.
    BinaryOwner,
    /// It is neither group- nor world-writable.
    BinaryWritable,
    /// The settings target is owned by the current user.
    SettingsOwner,
    /// The settings target does not escape its base through a symlink.
    SettingsSymlinkEscape,
}

/// A passed review: what will be registered and the binary's digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustReview {
    /// The path registered in vendor settings, unchanged from today.
    pub binary_path: String,
    /// Its verified canonical target.
    pub binary_canonical_path: String,
    /// Lower-case hex SHA-256 of the canonical target's bytes.
    pub binary_sha256: String,
    pub settings_path: String,
}

/// A refused review, rendered as an actionable `UNTRUSTED_ADAPTER` message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustRefusal {
    pub check: TrustCheck,
    pub path: String,
    /// The observed owner, mode or target, e.g. `mode 0775`.
    pub observed: String,
    /// The command or step that fixes it.
    pub fix: String,
}

/// `plugins.install.v1.record` payload: one row of `adapter_installations`
/// without its daemon-assigned `id` and `recorded_at_ms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallRecord {
    pub vendor: VendorId,
    pub scope: InstallScope,
    pub settings_path: String,
    pub binary_path: String,
    pub binary_canonical_path: Option<String>,
    pub binary_sha256: Option<String>,
    pub outcome: InstallOutcome,
    pub failed_check: Option<TrustCheck>,
}

/// The longest path either side stores (`adapter_installations` CHECK).
pub const MAX_PATH_BYTES: usize = 4096;

fn valid_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= MAX_PATH_BYTES && !path.chars().any(char::is_control)
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl TrustCheck {
    /// The stored `failed_check` name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BinaryCanonicalPath => "binary_canonical_path",
            Self::BinaryRegularFile => "binary_regular_file",
            Self::BinaryOwner => "binary_owner",
            Self::BinaryWritable => "binary_writable",
            Self::SettingsOwner => "settings_owner",
            Self::SettingsSymlinkEscape => "settings_symlink_escape",
        }
    }
}

impl InstallScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Workspace => "workspace",
        }
    }
}

impl InstallOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Refused => "refused",
        }
    }
}

impl InstallRecord {
    /// A passed review names its canonical binary and digest and no failed
    /// check; a refused one names its failed check. Only a switchable
    /// vendor has an installer.
    pub fn is_valid(&self) -> bool {
        let shape = match self.outcome {
            InstallOutcome::Passed => {
                self.failed_check.is_none()
                    && self
                        .binary_canonical_path
                        .as_deref()
                        .is_some_and(valid_path)
                    && self.binary_sha256.as_deref().is_some_and(valid_digest)
            }
            InstallOutcome::Refused => {
                self.failed_check.is_some()
                    && self.binary_canonical_path.as_deref().is_none_or(valid_path)
                    && self.binary_sha256.as_deref().is_none_or(valid_digest)
            }
        };
        shape
            && super::switch::is_switchable(self.vendor)
            && valid_path(&self.settings_path)
            && valid_path(&self.binary_path)
    }
}

/// Decode one `plugins.install.v1.record` payload.
pub fn decode_record(payload: &serde_json::Value) -> Result<InstallRecord, &'static str> {
    let record: InstallRecord = crate::policy::decode(payload, MAX_RECORD_BYTES)?;
    record
        .is_valid()
        .then_some(record)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

/// The reply to a stored record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordResult {
    pub recorded: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn passed() -> InstallRecord {
        InstallRecord {
            vendor: VendorId::Cursor,
            scope: InstallScope::User,
            settings_path: "/h/.cursor/hooks.json".into(),
            binary_path: "/b/arcctl".into(),
            binary_canonical_path: Some("/b/arcctl".into()),
            binary_sha256: Some("a".repeat(64)),
            outcome: InstallOutcome::Passed,
            failed_check: None,
        }
    }

    /// The record's wire names match migration 0013's CHECK vocabulary, and
    /// incomplete, unknown-vendor and oversized records are refused.
    #[test]
    fn record_shapes_follow_the_table_constraints() {
        let record = passed();
        let wire = json!(record);
        assert_eq!(wire["scope"], "user");
        assert_eq!(wire["outcome"], "passed");
        assert_eq!(decode_record(&wire).unwrap(), record);
        let refused = InstallRecord {
            outcome: InstallOutcome::Refused,
            failed_check: Some(TrustCheck::BinaryWritable),
            binary_canonical_path: None,
            binary_sha256: None,
            ..passed()
        };
        assert_eq!(json!(refused)["failed_check"], "binary_writable");
        assert!(decode_record(&json!(refused)).is_ok());
        for check in [
            TrustCheck::BinaryCanonicalPath,
            TrustCheck::BinaryRegularFile,
            TrustCheck::BinaryOwner,
            TrustCheck::BinaryWritable,
            TrustCheck::SettingsOwner,
            TrustCheck::SettingsSymlinkEscape,
        ] {
            assert_eq!(json!(check), check.as_str());
        }
        for invalid in [
            InstallRecord {
                failed_check: Some(TrustCheck::BinaryOwner),
                ..passed()
            },
            InstallRecord {
                binary_sha256: Some("A".repeat(64)),
                ..passed()
            },
            InstallRecord {
                binary_canonical_path: None,
                ..passed()
            },
            InstallRecord {
                failed_check: None,
                ..refused.clone()
            },
            InstallRecord {
                settings_path: String::new(),
                ..passed()
            },
            InstallRecord {
                binary_path: "/b/\narcctl".into(),
                ..passed()
            },
            InstallRecord {
                settings_path: "/".repeat(MAX_PATH_BYTES + 1),
                ..passed()
            },
        ] {
            assert!(decode_record(&json!(invalid)).is_err(), "{invalid:?}");
        }
        let mut unknown = json!(passed());
        unknown["extra"] = json!(1);
        assert!(decode_record(&unknown).is_err());
        let mut no_vendor = json!(passed());
        no_vendor["vendor"] = json!("not-a-vendor");
        assert!(decode_record(&no_vendor).is_err());
        for vendor in super::super::switch::SWITCHABLE {
            let record = InstallRecord { vendor, ..passed() };
            assert_eq!(decode_record(&json!(record)).unwrap(), record);
        }
    }
}
