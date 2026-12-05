//! The read-only scan of a PreToolUse-style JSON hook settings file, which
//! `plugins health` and the override scan (VND-012, VND-015) read through
//! `VendorAdapter::scan_hook`. It finds ARC's entry with the adapter's own
//! recogniser and lists the later entries on the same shell tool. Moved
//! from `plugins/override_scan.rs` unchanged; it never writes or runs.
use serde_json::Value;
use std::{fs, io, path::Path};

/// The command every health probe asks the hook to manage.
pub(crate) const PROBE_COMMAND: &str = "cargo build";

/// ARC's entry in one vendor settings file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HookScan {
    /// No settings file, or no ARC entry in it.
    NotInstalled,
    /// The settings file exists but cannot be read as the vendor's JSON.
    Unreadable,
    Installed {
        /// 1-based position of ARC's entry in the event's list.
        position: u32,
        /// The hook command exactly as the settings file records it.
        command: String,
        /// 1-based positions of later entries on the same shell tool.
        overriding: Vec<u32>,
        /// The entry is a Guard (deny) entry rather than a rewrite entry.
        guard: bool,
    },
}

pub(crate) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether a matcher selects `tool`: absent, empty or `*` match every tool;
/// a plain alternation (`Bash`, `Edit|Write`, `^Shell$`) matches by name; any
/// other regular expression may match, so it is treated as matching.
pub(crate) fn matches_tool(matcher: Option<&Value>, tool: &str) -> bool {
    let Some(matcher) = matcher.and_then(Value::as_str) else {
        return true;
    };
    if matcher.is_empty() || matcher == "*" {
        return true;
    }
    let plain = matcher
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '|' | '^' | '$'));
    !plain
        || matcher.split('|').any(|alternative| {
            let name = alternative.strip_prefix('^').unwrap_or(alternative);
            name.strip_suffix('$').unwrap_or(name) == tool
        })
}

/// Scan `settings` (a symlink is followed as the installer does) for the
/// `hooks.<key>` list. `recogniser` is built from the resolved path (so it
/// can read ARC's identity sidecar) and returns ARC's command for an entry;
/// later entries whose matcher selects `tool` are reported by position.
pub(crate) fn scan<R: Fn(&Value) -> Option<String>>(
    settings: &Path,
    (key, tool): (&str, &str),
    recogniser: impl FnOnce(&Path) -> R,
) -> HookScan {
    let resolved = fs::canonicalize(settings).unwrap_or_else(|_| settings.to_path_buf());
    let bytes = match read(&resolved) {
        Ok(None) => return HookScan::NotInstalled,
        Ok(Some(bytes)) => bytes,
        Err(_) => return HookScan::Unreadable,
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return HookScan::Unreadable;
    };
    let Some(entries) = value["hooks"][key].as_array() else {
        return HookScan::NotInstalled;
    };
    let recognise = recogniser(&resolved);
    let Some((index, command)) = entries
        .iter()
        .enumerate()
        .find_map(|(i, entry)| recognise(entry).map(|c| (i, c)))
    else {
        return HookScan::NotInstalled;
    };
    let position = |i: usize| u32::try_from(i + 1).unwrap_or(u32::MAX);
    HookScan::Installed {
        position: position(index),
        command,
        overriding: entries
            .iter()
            .enumerate()
            .skip(index + 1)
            .filter(|(_, entry)| matches_tool(entry.get("matcher"), tool))
            .map(|(i, _)| position(i))
            .collect(),
        guard: false,
    }
}
