//! The off-writer decision on one conversation record (SRS 12.8): every
//! condition must hold, and the first that fails names the protection.
//!
//! 1. The record is the same regular file, reached through its identity
//!    path (`device:inode`, [`super::locate`]), and its current path can be
//!    read in memory; gone means forget it, anything else `path changed`.
//! 2. PROVEN ownership: every birth came through the installed hook route
//!    with a vendor and a session; otherwise `ownership_unverified`
//!    (INFERRED and UNKNOWN records are inventory only).
//! 3. A standalone record in a recognized vendor format ([`super::format`]):
//!    otherwise `not a standalone file` or `unsupported format`.
//! 4. No active or resumed session and no related agent process: no running
//!    managed job of the session and no live launching shell or agent
//!    process (an unreadable one counts as live): `owner session active`.
//! 5. No process holds the record open (`open file`), read through
//!    `arc_platform::open_files::open_paths` for every other process.
//! 6. Past the internal TTL since its last activity, the later of the file's
//!    mtime and the latest hook observation, on the sweep clock
//!    (`cadence_now_ms`): otherwise `too recent`.
use super::{
    format::{self, Format},
    locate,
    store::Record,
};
use crate::sweep::project::{identity::Node, inactivity::ProcessActivity};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_ipc::sweep::owned as reasons;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const LEVEL_PROVEN: &str = "PROVEN";

/// What the recorded file looks like now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileState {
    Same,
    Gone,
    Changed,
}

/// The current state of the file `node` recorded, through its identity
/// path (a node addressed any other way is never ours to delete).
pub(super) fn state(node: &Node) -> FileState {
    if !locate::addressed(node) {
        return FileState::Changed;
    }
    match fs::symlink_metadata(&node.path) {
        Ok(m) if m.file_type().is_file() && (m.dev(), m.ino()) == (node.device, node.inode) => {
            FileState::Same
        }
        Ok(_) => FileState::Changed,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileState::Gone,
        Err(_) => FileState::Changed,
    }
}

/// The record's `device:inode` now; `Ok(None)` when gone (the validator's
/// identity read).
pub(super) fn identity(path: &Path) -> std::io::Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(Some(format!("{}:{}", m.dev(), m.ino()))),
        Ok(_) => Ok(Some("not-a-file".into())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Allocated bytes of the file at `path` (0 when gone).
pub(super) fn allocated(path: &Path) -> u64 {
    fs::symlink_metadata(path).map_or(0, |m| m.blocks().saturating_mul(512))
}

pub(super) fn live(identity: &ProcessIdentity) -> bool {
    !matches!(
        probe_live(identity),
        IdentityStatus::Missing | IdentityStatus::Mismatch
    )
}

/// The decision and the metadata `conversation_records` keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Facts {
    pub(super) state: FileState,
    pub(super) format: Format,
    pub(super) size_bytes: u64,
    pub(super) allocated_bytes: u64,
    pub(super) mtime_ms: u64,
    pub(super) last_activity_ms: u64,
    pub(super) protection: Option<&'static str>,
    /// The record's current path, in memory only (never stored).
    pub(super) current: Option<PathBuf>,
}

impl Facts {
    /// `size:mtime:device:inode`; metadata only.
    pub(super) fn fingerprint(&self, node: &Node) -> String {
        format!(
            "{}:{}:{}:{}",
            self.size_bytes, self.mtime_ms, node.device, node.inode
        )
    }
}

/// True when the record's session or a related agent process is active.
pub(super) fn session_active(record: &Record) -> bool {
    record.running.iter().any(live)
        || record
            .processes
            .iter()
            .any(|process| process.as_ref().is_none_or(live))
}

/// Decide one record now.
pub(super) fn decide(
    record: &Record,
    activity: &ProcessActivity,
    now_ms: u64,
    ttl_ms: u64,
) -> Facts {
    let path = Path::new(&record.node.path);
    let mut state = state(&record.node);
    let current = (state == FileState::Same)
        .then(|| locate::resolve(&record.node))
        .flatten();
    if state == FileState::Same && current.is_none() {
        state = FileState::Changed;
    }
    let metadata = fs::symlink_metadata(path).ok();
    let mtime_ms = metadata
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let mut facts = Facts {
        state,
        format: Format::Unsupported,
        size_bytes: metadata.as_ref().map_or(0, fs::Metadata::len),
        allocated_bytes: metadata
            .as_ref()
            .map_or(0, |m| m.blocks().saturating_mul(512)),
        mtime_ms,
        last_activity_ms: mtime_ms.max(record.observed_at_ms),
        protection: None,
        current,
    };
    let Some(current) = facts.current.clone() else {
        facts.protection = Some(reasons::PROTECTION_PATH_CHANGED);
        return facts;
    };
    facts.format = format::decide(&current, record.vendor.as_deref());
    facts.protection = if !record.hooked || record.level != LEVEL_PROVEN {
        Some(reasons::PROTECTION_OWNERSHIP_UNVERIFIED)
    } else if facts.format == Format::NotStandalone {
        Some(reasons::PROTECTION_NOT_STANDALONE)
    } else if facts.format == Format::Unsupported {
        Some(reasons::PROTECTION_UNSUPPORTED_FORMAT)
    } else if session_active(record) {
        Some(reasons::PROTECTION_OWNER_SESSION_ACTIVE)
    } else if activity.open_inside(&current) {
        Some(reasons::PROTECTION_OPEN_FILE)
    } else if now_ms.saturating_sub(facts.last_activity_ms) < ttl_ms {
        Some(reasons::PROTECTION_TOO_RECENT)
    } else {
        None
    };
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(path: &Path) -> Record {
        let m = fs::symlink_metadata(path).unwrap();
        Record {
            resource_id: "r".into(),
            resource_identity: "i".into(),
            node: Node {
                path: locate::identity_path(m.dev(), m.ino()),
                device: m.dev(),
                inode: m.ino(),
            },
            level: LEVEL_PROVEN.into(),
            hooked: true,
            vendor: Some("claude-code".into()),
            session_key: Some("a".repeat(64)),
            observed_at_ms: 0,
            processes: Vec::new(),
            running: Vec::new(),
        }
    }

    #[test]
    fn every_condition_must_hold_and_the_first_failure_names_the_protection() {
        let dir = std::env::temp_dir().join(format!("arc-conv-facts-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.jsonl");
        fs::write(&file, b"{\"type\":\"user\",\"version\":\"2.0.0\"}\n").unwrap();
        let none = ProcessActivity::default();
        let day = 24 * 60 * 60 * 1000;
        let base = record(&file);
        let late = decide(&base, &none, u64::MAX / 2, day);
        assert_eq!(late.protection, None, "{late:?}");
        assert_eq!(late.format, Format::Supported(format::CLAUDE_CODE_V1));
        let recent = decide(&base, &none, late.last_activity_ms + 1, day);
        assert_eq!(recent.protection, Some(reasons::PROTECTION_TOO_RECENT));
        let unverified = Record {
            hooked: false,
            ..base.clone()
        };
        let now = u64::MAX / 2;
        assert_eq!(
            decide(&unverified, &none, now, day).protection,
            Some(reasons::PROTECTION_OWNERSHIP_UNVERIFIED)
        );
        let unknown_agent = Record {
            processes: vec![None],
            ..base.clone()
        };
        assert_eq!(
            decide(&unknown_agent, &none, now, day).protection,
            Some(reasons::PROTECTION_OWNER_SESSION_ACTIVE)
        );
        let mut held = ProcessActivity::default();
        held.open.push(fs::canonicalize(&file).unwrap());
        assert_eq!(
            decide(&base, &held, now, day).protection,
            Some(reasons::PROTECTION_OPEN_FILE)
        );
        let codex = Record {
            vendor: Some("codex".into()),
            ..base.clone()
        };
        assert_eq!(
            decide(&codex, &none, now, day).protection,
            Some(reasons::PROTECTION_UNSUPPORTED_FORMAT)
        );
        fs::remove_file(&file).unwrap();
        assert_eq!(decide(&base, &none, now, day).state, FileState::Gone);
        fs::write(&file, b"{\"type\":\"user\"}\n").unwrap();
        assert_eq!(state(&base.node), FileState::Gone, "a new inode");
        // A node addressed by its name is never the claimed record.
        let named = Node {
            path: fs::canonicalize(&file).unwrap().to_str().unwrap().into(),
            ..base.node.clone()
        };
        assert_eq!(state(&named), FileState::Changed);
        let _ = fs::remove_dir_all(&dir);
    }
}
