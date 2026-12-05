//! Verified package update `plugins.update.v1` (VND-016; SRS §5.6 L471).
//!
//! Lane C owns this module in wave 2 (contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`). An ARC package directory
//! `<dir>` is accompanied, beside it and never inside it, by a checksum
//! manifest `<dir>.arc-manifest.json` ([`PackageManifest`]: per-file
//! SHA-256) and a detached Ed25519 signature `<dir>.arc-manifest.json.sig`
//! ([`DetachedSignature`]) over the manifest file's exact bytes. Signing keys
//! come only from an explicit user-pinned trusted-key file ([`TrustedKeys`]).
//! `arcctl plugins update` verifies both before any write; a refusal is
//! sent once as [`OPERATION_REFUSAL`], and the daemon appends one
//! `security.denied` audit row. Constants and decoding alone never
//! advertise or enable a daemon route.
use super::{install_record::InstallScope, VendorId};
use serde::{Deserialize, Serialize};

pub const CAPABILITY: &str = "plugins.update.v1";
/// One refused update, recorded as a `security.denied` audit row.
pub const OPERATION_REFUSAL: &str = "plugins.update.v1.refusal";
/// Held beside the socket for the daemon lifetime once Lane C advertises it.
pub const ADVERTISEMENT: &str = ".plugins-update-v1";
/// The manifest file is `<package dir>` followed by this suffix.
pub const MANIFEST_SUFFIX: &str = ".arc-manifest.json";
/// The detached signature file is `<package dir>` followed by this suffix.
pub const SIGNATURE_SUFFIX: &str = ".arc-manifest.json.sig";
pub const FORMAT_VERSION: u32 = 1;
/// The only signature algorithm.
pub const ALGORITHM_ED25519: &str = "ed25519";
/// Largest accepted manifest, signature or trusted-key file, in bytes.
pub const MAX_FILE_BYTES: usize = 256 * 1024;
/// Largest accepted refusal payload, in bytes.
pub const MAX_REFUSAL_BYTES: usize = 3 * 4096 + 512;
/// The longest path a manifest or refusal carries.
pub const MAX_PATH_BYTES: usize = 4096;

/// One package file and the lower-case hex SHA-256 of its bytes. `path` is
/// relative to the package root, `/`-separated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestFile {
    pub path: String,
    pub sha256: String,
}

/// `<dir>.arc-manifest.json`: every package file, in path order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageManifest {
    pub format_version: u32,
    pub vendor: VendorId,
    pub files: Vec<ManifestFile>,
}

/// `<dir>.arc-manifest.json.sig`: an Ed25519 signature over the manifest
/// file's bytes, by the key named `key_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetachedSignature {
    pub format_version: u32,
    pub algorithm: String,
    pub key_id: String,
    /// Lower-case hex, 64 bytes.
    pub signature: String,
}

/// One pinned public key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedKey {
    pub key_id: String,
    pub algorithm: String,
    /// Lower-case hex, 32 bytes.
    pub public_key: String,
}

/// The user-pinned trusted-key file passed as `--trusted-keys FILE`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedKeys {
    pub format_version: u32,
    pub keys: Vec<TrustedKey>,
}

/// The check an update failed; each names its refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateCheck {
    /// A package file's bytes differ from the digest the manifest records.
    FileTampered,
    /// The manifest does not describe the package: a listed file is
    /// missing, an unlisted file is present, or a digest is malformed.
    ChecksumMismatch,
    /// No detached signature file beside the package.
    SignatureMissing,
    /// The signature does not verify over the manifest bytes.
    SignatureInvalid,
    /// The signing key is not in the trusted-key file.
    KeyUnknown,
    /// A manifest path is absolute, has `..`, or leaves the package.
    PathEscape,
}

impl UpdateCheck {
    pub const ALL: [Self; 6] = [
        Self::FileTampered,
        Self::ChecksumMismatch,
        Self::SignatureMissing,
        Self::SignatureInvalid,
        Self::KeyUnknown,
        Self::PathEscape,
    ];

    /// The wire and message name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FileTampered => "file_tampered",
            Self::ChecksumMismatch => "checksum_mismatch",
            Self::SignatureMissing => "signature_missing",
            Self::SignatureInvalid => "signature_invalid",
            Self::KeyUnknown => "key_unknown",
            Self::PathEscape => "path_escape",
        }
    }
}

/// `plugins.update.v1.refusal` payload: one refused update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRefusal {
    pub vendor: VendorId,
    pub scope: InstallScope,
    /// The `--package` directory.
    pub package_path: String,
    pub check: UpdateCheck,
    /// The file, key file or manifest path the check names.
    pub subject: String,
}

/// The reply to a recorded refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefusalResult {
    pub recorded: bool,
}

fn valid_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= MAX_PATH_BYTES && !path.chars().any(char::is_control)
}

impl UpdateRefusal {
    pub fn is_valid(&self) -> bool {
        valid_path(&self.package_path) && valid_path(&self.subject)
    }
}

/// Decode one `plugins.update.v1.refusal` payload.
pub fn decode_refusal(payload: &serde_json::Value) -> Result<UpdateRefusal, &'static str> {
    let refusal: UpdateRefusal = crate::policy::decode(payload, MAX_REFUSAL_BYTES)?;
    refusal
        .is_valid()
        .then_some(refusal)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Every check has one stable snake_case wire name, and a refusal with
    /// an unknown field, an unknown check or a control character is refused.
    #[test]
    fn refusals_name_their_check_and_decode_strictly() {
        for check in UpdateCheck::ALL {
            assert_eq!(json!(check), check.as_str());
        }
        let refusal = UpdateRefusal {
            vendor: VendorId::Codex,
            scope: InstallScope::User,
            package_path: "/fixture/update".into(),
            check: UpdateCheck::SignatureInvalid,
            subject: "/fixture/update.arc-manifest.json.sig".into(),
        };
        assert_eq!(decode_refusal(&json!(refusal)).unwrap(), refusal);
        for (key, value) in [
            ("extra", json!(1)),
            ("check", json!("unsigned")),
            ("subject", json!("/a\nb")),
            ("package_path", json!("")),
        ] {
            let mut wire = json!(refusal);
            wire[key] = value;
            assert!(decode_refusal(&wire).is_err(), "{key}");
        }
    }
}
