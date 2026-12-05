//! The conversation record of one hook event (SRS 12.8; Lane A,
//! conversation-cache contract).
//!
//! [`observed`] reads the record path the vendor's hook payload documents
//! for the event's session and returns the record's identity path,
//! `/.vol/<device>/<inode>` (the macOS volfs path that addresses a file by
//! its `device:inode`), never the documented path itself.
//! `usage_fields::annotate` calls it only while the daemon holds
//! `arc_ipc::meter::usage::ADVERTISEMENT_V2` and the event names a session,
//! and writes [`option`] after `--arc-session`, so `hook-exec` scopes it as
//! the run's `BirthEvent::record_path`.
//!
//! Claude Code names its transcript file after the raw session id (and Codex
//! embeds it in its rollout file name), so the documented path never leaves
//! this process: the rewritten command, the child's streams and SQLite only
//! ever see the identity path (AT-TRF-09, VND-009: no raw id is stored). A
//! missing record, a symlink, a directory or a device (`/dev/null`) is not a
//! record and adds nothing, so the rewrite stays exactly today's. The
//! record's contents are never read here.
//!
//! Documented payload fields (official vendor documentation):
//! - Claude Code: every hook event carries `session_id` and
//!   `transcript_path`, "Path to conversation JSON"
//!   (<https://code.claude.com/docs/en/hooks#common-input-fields>).
//! - Codex: every command hook carries `session_id` and `transcript_path`
//!   (`string | null`), "Path to the session transcript file, if any"
//!   (<https://learn.chatgpt.com/docs/hooks>).
//!
//! No other vendor documents a record path in its hook payload, so none is
//! read for them. Observation is not authority to delete: the daemon still
//! applies its per-version format rules (`arc-daemon` `sweep/conversation`).
use super::Vendor;
use arc_ipc::sweep::birth::MAX_TEXT_BYTES;
use serde_json::Value;
use std::{os::unix::fs::MetadataExt, path::Path};

/// The documented payload field of the record path.
const FIELD: &str = "transcript_path";

/// The identity path of the regular file `path` names, or `None`.
fn identity_path(path: &Path) -> Option<String> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    metadata
        .file_type()
        .is_file()
        .then(|| format!("/.vol/{}/{}", metadata.dev(), metadata.ino()))
}

/// The hook-observed record of `event` as its identity path, or `None`.
pub(super) fn observed(vendor: Vendor, event: &Value) -> Option<String> {
    if !matches!(vendor, Vendor::Claude | Vendor::Codex) {
        return None;
    }
    let path = event.get(FIELD)?.as_str()?;
    let bounded = !path.is_empty()
        && path.len() <= MAX_TEXT_BYTES
        && !path.chars().any(char::is_control)
        && Path::new(path).is_absolute();
    bounded.then(|| identity_path(Path::new(path))).flatten()
}

/// The ` --arc-record <path>` option, POSIX single-quoted.
pub(super) fn option(path: &str) -> String {
    format!(" --arc-record '{}'", path.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_option_quotes_the_path_for_the_rewritten_shell_command() {
        assert_eq!(option("/h/a b.jsonl"), " --arc-record '/h/a b.jsonl'");
        assert_eq!(option("/h/it's"), " --arc-record '/h/it'\\''s'");
    }

    #[test]
    fn only_an_existing_documented_record_is_observed_and_only_by_identity() {
        let dir = std::env::temp_dir().join(format!("arc-record-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let session = "3acb5359-ba96-4012-935e-ec726553d47c";
        let file = dir.join(format!("{session}.jsonl"));
        std::fs::write(&file, b"{}\n").unwrap();
        let link = dir.join("link.jsonl");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let m = std::fs::metadata(&file).unwrap();
        let identity = format!("/.vol/{}/{}", m.dev(), m.ino());
        let event = json!({"session_id": session, "transcript_path": file});
        assert_eq!(observed(Vendor::Claude, &event), Some(identity.clone()));
        assert_eq!(observed(Vendor::Codex, &event), Some(identity.clone()));
        assert!(!identity.contains(session), "the raw id left the hook");
        // The identity path reaches the same file without its name.
        let by_id = std::fs::symlink_metadata(&identity).unwrap();
        assert_eq!((by_id.dev(), by_id.ino()), (m.dev(), m.ino()));
        // A vendor that documents no record path is never read.
        assert_eq!(observed(Vendor::Cursor, &event), None);
        for bad in [
            json!({"transcript_path": format!("{session}.jsonl")}),
            json!({"transcript_path": ""}),
            json!({"transcript_path": null}),
            json!({"transcript_path": 7}),
            json!({"transcript_path": "/h/a\nb.jsonl"}),
            json!({"transcript_path": "/dev/null"}),
            json!({"transcript_path": dir.join("missing.jsonl")}),
            json!({"transcript_path": link}),
            json!({"transcript_path": dir}),
            json!({}),
        ] {
            assert_eq!(observed(Vendor::Claude, &bad), None, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
