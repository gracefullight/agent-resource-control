//! Lane A wire types: User-Scoped Project Sweep (SRS 12.14, SWP-026..031).
//! Wave 1 (contract) fixes the request/reply shapes of `sweep.roots`, the
//! catalogue ages and the protection reasons; Lane A owns this file from
//! wave 2 and may extend it compatibly.
use super::{decode, MAX_REQUEST_BYTES, MAX_RESULT_BYTES};
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Build outputs older than this are candidates (`sweeper.build_artifacts`).
pub const BUILD_OUTPUT_DAYS: u64 = 30;
/// Dependency directories older than this (`sweeper.dependency_dirs`).
pub const DEPENDENCY_DAYS: u64 = 90;
/// The default scan period (SWP-027).
pub const SCAN_PERIOD_MS: u64 = 24 * 60 * 60 * 1000;
pub const MAX_PATH_BYTES: usize = 4096;

/// Protection reasons recorded in the ledger and shown in Activity.
pub const PROTECTION_ACTIVE_PROCESS: &str = "active process";
pub const PROTECTION_OPEN_FILE: &str = "open file";
pub const PROTECTION_RECENT_GIT_ACTIVITY: &str = "recent Git activity";
pub const PROTECTION_PATH_CHANGED: &str = "path changed";
/// The candidate tree changed after the cutoff (SRS 12.14 condition 1).
pub const PROTECTION_RECENTLY_MODIFIED: &str = "recently modified";
/// The candidate is not on its registered root's filesystem (condition 4).
pub const PROTECTION_OTHER_FILESYSTEM: &str = "different filesystem";
/// The tree could not be read completely, so inactivity is unproven.
pub const PROTECTION_SCAN_INCOMPLETE: &str = "scan incomplete";
/// The candidate tree holds data that is never deleted (SWP-031): Git
/// metadata, a `.env` file or a local database.
pub const PROTECTION_PROJECT_DATA: &str = "protected project data";
/// A claim was interrupted by a restart before deletion started.
pub const PROTECTION_INTERRUPTED: &str = "interrupted";

/// The registered path is not an existing directory.
pub const ERROR_ROOT_INVALID: &str = "SWEEP_ROOT_INVALID";
/// The path is inside, or contains, a registered root.
pub const ERROR_ROOT_OVERLAP: &str = "SWEEP_ROOT_OVERLAP";
/// No registered root has this path.
pub const ERROR_ROOT_NOT_REGISTERED: &str = "SWEEP_ROOT_NOT_REGISTERED";

/// The owner-facing sentence for a roots error code, if it is one.
pub fn roots_error_message(code: &str) -> Option<&'static str> {
    match code {
        ERROR_ROOT_INVALID => Some("The folder does not exist or is not a directory."),
        ERROR_ROOT_OVERLAP => {
            Some("The folder is inside, or contains, a registered folder: remove that one first.")
        }
        ERROR_ROOT_NOT_REGISTERED => {
            Some("The folder is not registered: list folders with arcctl sweep roots list.")
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum RootsRequest {
    Add { path: String },
    Remove { path: String },
    Pause { path: String },
    Resume { path: String },
    List {},
}
impl RootsRequest {
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Add { path }
            | Self::Remove { path }
            | Self::Pause { path }
            | Self::Resume { path } => Some(path),
            Self::List {} => None,
        }
    }
    pub fn is_mutation(&self) -> bool {
        !matches!(self, Self::List {})
    }
    pub fn is_valid(&self) -> bool {
        self.path().is_none_or(|path| {
            path.starts_with('/')
                && path.len() <= MAX_PATH_BYTES
                && !path.chars().any(char::is_control)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RootState {
    Active,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootEntry {
    /// The canonical path the owner registered (shown only to the owner).
    pub path: String,
    pub state: RootState,
    pub registered_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_scan_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_scan_at_ms: Option<u64>,
    /// Outstanding candidates under this root: recorded, not protected and
    /// not yet deleted (a scan-only pass leaves them here).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub candidate_count: u64,
    /// Candidates under this root currently kept by a protection reason.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub protected_count: u64,
    /// The most frequent protection reason among them (ties: alphabetical).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_protection_reason: Option<String>,
    /// Bytes actually reclaimed under this root (measured, never estimated).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reclaimed_bytes: u64,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootsResult {
    pub roots: Vec<RootEntry>,
    /// `sweeper.project_roots` after this request.
    pub project_roots_enabled: bool,
    /// False for `list` and for a mutation that found nothing to change.
    pub changed: bool,
}

/// The one-time scope and permanent-deletion notice printed before a root
/// is registered (SWP-026, SRS 15.5).
pub fn registration_notice(path: &str, dependency_dirs: bool) -> String {
    format!(
        "Registering {path} for Project Sweep.\n\
         ARC scans Git repositories under this folder every 24 hours and deletes only \
         gitignored, known generated paths:\n\
         - build output (target/, dist/, build/, .next/ ...) inactive for {BUILD_OUTPUT_DAYS} days\n\
         - dependency directories (node_modules/, .venv/ ...) inactive for {DEPENDENCY_DAYS} days, \
         only when Delete Unused Dependencies is ON (currently {})\n\
         Tracked files, .env and every gitignored file outside this catalogue are never deleted.\n\
         Permanent removal: deleted files do not go to the Trash and cannot be undone.\n\
         Pause or remove this folder with: arcctl sweep roots pause|remove <path>",
        if dependency_dirs { "ON" } else { "OFF" }
    )
}

pub fn decode_roots(payload: &Value) -> Result<RootsRequest, &'static str> {
    let request: RootsRequest = decode(payload, MAX_REQUEST_BYTES)?;
    request
        .is_valid()
        .then_some(request)
        .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_roots_result(value: &Value) -> Result<RootsResult, &'static str> {
    decode(value, MAX_RESULT_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(value: Value) -> RootEntry {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn root_figures_are_optional_and_omitted_when_empty() {
        let old = json!({"path": "/p", "state": "active", "registered_at_ms": 1});
        let parsed = entry(old.clone());
        assert_eq!(
            (
                parsed.candidate_count,
                parsed.protected_count,
                parsed.reclaimed_bytes,
                parsed.top_protection_reason.as_deref(),
            ),
            (0, 0, 0, None)
        );
        assert_eq!(serde_json::to_value(&parsed).unwrap(), old);
        let full = json!({
            "path": "/p", "state": "paused", "registered_at_ms": 1,
            "candidate_count": 2, "protected_count": 3,
            "top_protection_reason": "open file", "reclaimed_bytes": 4096
        });
        assert_eq!(serde_json::to_value(entry(full.clone())).unwrap(), full);
    }
}
