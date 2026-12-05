//! Per-version vendor format rules of local conversation records (SRS 12.8).
//!
//! A record is deletable only in a format this module recognizes for the
//! vendor its hook births named; anything else (an unknown vendor, a vendor
//! whose local storage is not documented, or a changed format) is
//! inventory-only, protected `unsupported format`. A file inside a database
//! (SQLite, or a LevelDB directory) is never a standalone record: protected
//! `not a standalone file`. The checks read at most [`HEAD_BYTES`] and keep
//! only the decision: no conversation text is stored, logged or sent.
//!
//! Adapters:
//! - **Claude Code `claude-code.jsonl.1`.** Hooks document
//!   `transcript_path`, "Path to conversation JSON"
//!   (<https://code.claude.com/docs/en/hooks#common-input-fields>), and the
//!   local storage documents `~/.claude/projects/<project>/<session>.jsonl`
//!   as the plaintext conversation transcript, which Claude Code itself ages
//!   out after `cleanupPeriodDays`
//!   (<https://code.claude.com/docs/en/claude-directory#application-data>).
//!   Rule: a `.jsonl` file whose complete lines in the head are each one
//!   JSON object with a string `type`; every `version` such a line carries
//!   is a Claude Code 1.x or 2.x version. Another major version is a changed
//!   format.
//! - **Codex: none.** Codex hooks document `transcript_path`
//!   (<https://learn.chatgpt.com/docs/hooks>), but the same page states the
//!   transcript format "isn't a stable interface for hooks and may change
//!   over time", and no official page documents the local session storage.
//!   Codex records are observed and listed, never deleted.
use std::{fs, io::Read, path::Path};

/// Bytes of the head read to decide the format.
pub(super) const HEAD_BYTES: u64 = 64 * 1024;
const SQLITE_MAGIC: &[u8] = b"SQLite format 3\0";
/// The Claude Code adapter's format version.
pub(super) const CLAUDE_CODE_V1: &str = "claude-code.jsonl.1";
/// Claude Code major versions whose transcripts the adapter reads.
const CLAUDE_CODE_MAJORS: [u64; 2] = [1, 2];

/// The decision on one record's format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    /// A recognized standalone record in this adapter version.
    Supported(&'static str),
    /// No adapter for this vendor or version.
    Unsupported,
    /// A database file or a file inside a database directory.
    NotStandalone,
}

/// The `vendor_format_version` recorded for a decision.
pub(super) fn version(format: Format) -> &'static str {
    match format {
        Format::Supported(version) => version,
        Format::Unsupported => "unsupported",
        Format::NotStandalone => "not-standalone",
    }
}

/// True when `dir` holds a LevelDB database (`CURRENT`, `LOCK` and a
/// `MANIFEST-*`).
fn leveldb(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let (mut current, mut lock, mut manifest) = (false, false, false);
    for entry in entries.take(4096).flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        current |= name == "CURRENT";
        lock |= name == "LOCK";
        manifest |= name.starts_with("MANIFEST-");
    }
    current && lock && manifest
}

fn head(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(HEAD_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn claude_major(version: &str) -> Option<u64> {
    version.split('.').next()?.parse().ok()
}

/// The Claude Code rule over the head of a record.
fn claude_code(head: &[u8], whole: bool) -> bool {
    let text = match std::str::from_utf8(head) {
        Ok(text) => text,
        // A cut inside a multi-byte character at the head's end.
        Err(error) if !whole => match std::str::from_utf8(&head[..error.valid_up_to()]) {
            Ok(text) => text,
            Err(_) => return false,
        },
        Err(_) => return false,
    };
    let mut lines: Vec<&str> = text.split('\n').collect();
    if !whole || !text.ends_with('\n') {
        // The last line may be cut by the head or still being written.
        lines.pop();
    }
    let mut seen = false;
    for line in lines.into_iter().filter(|line| !line.trim().is_empty()) {
        let Ok(serde_json::Value::Object(object)) = serde_json::from_str(line) else {
            return false;
        };
        if !object.get("type").is_some_and(serde_json::Value::is_string) {
            return false;
        }
        if let Some(version) = object.get("version") {
            let major = version.as_str().and_then(claude_major);
            if !major.is_some_and(|m| CLAUDE_CODE_MAJORS.contains(&m)) {
                return false;
            }
        }
        seen = true;
    }
    seen
}

/// Decide the format of the regular file at `path` for `vendor`.
pub(super) fn decide(path: &Path, vendor: Option<&str>) -> Format {
    let Some(head) = head(path) else {
        return Format::Unsupported;
    };
    if head.starts_with(SQLITE_MAGIC) || path.parent().is_some_and(leveldb) {
        return Format::NotStandalone;
    }
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(u64::MAX);
    let whole = size <= HEAD_BYTES;
    match vendor {
        Some("claude-code")
            if path.extension().is_some_and(|ext| ext == "jsonl") && claude_code(&head, whole) =>
        {
            Format::Supported(CLAUDE_CODE_V1)
        }
        _ => Format::Unsupported,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_claude_code_v1_or_v2_jsonl_record_is_supported() {
        let dir = std::env::temp_dir().join(format!("arc-conv-format-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            fs::write(&path, bytes).unwrap();
            path
        };
        let good = write(
            "s.jsonl",
            b"{\"type\":\"user\",\"version\":\"2.1.327\"}\n{\"type\":\"assistant\"}\n",
        );
        let claude = Some("claude-code");
        assert_eq!(decide(&good, claude), Format::Supported(CLAUDE_CODE_V1));
        // Another vendor, or a vendor without an adapter, is unsupported.
        assert_eq!(decide(&good, Some("codex")), Format::Unsupported);
        assert_eq!(decide(&good, None), Format::Unsupported);
        let changed = write("v3.jsonl", b"{\"type\":\"user\",\"version\":\"3.0.0\"}\n");
        assert_eq!(decide(&changed, claude), Format::Unsupported);
        let untyped = write("u.jsonl", b"{\"role\":\"user\"}\n");
        assert_eq!(decide(&untyped, claude), Format::Unsupported);
        let text = write("t.jsonl", b"plain chat text\n");
        assert_eq!(decide(&text, claude), Format::Unsupported);
        let empty = write("e.jsonl", b"");
        assert_eq!(decide(&empty, claude), Format::Unsupported);
        let other = write("s.json", b"{\"type\":\"user\"}\n");
        assert_eq!(decide(&other, claude), Format::Unsupported);
        let sqlite = write("db.jsonl", b"SQLite format 3\0rest");
        assert_eq!(decide(&sqlite, claude), Format::NotStandalone);
        let ldb = dir.join("leveldb");
        fs::create_dir_all(&ldb).unwrap();
        for name in ["CURRENT", "LOCK", "MANIFEST-000001"] {
            fs::write(ldb.join(name), b"x").unwrap();
        }
        fs::write(ldb.join("000003.jsonl"), b"{\"type\":\"user\"}\n").unwrap();
        assert_eq!(
            decide(&ldb.join("000003.jsonl"), claude),
            Format::NotStandalone
        );
        assert_eq!(version(Format::Unsupported), "unsupported");
        let _ = fs::remove_dir_all(&dir);
    }
}
