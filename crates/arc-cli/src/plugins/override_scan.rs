//! Lane C: override detection (VND-015 item 1), read by `plugins list` and
//! `plugins health`. Reads each vendor's settings file without changing it,
//! finds ARC's entry with each vendor adapter's recogniser
//! (`VendorAdapter::scan_hook`, `registry::hook_scan`), and reports an
//! `arc_ipc::plugins::health::OverrideWarning` for each later PreToolUse
//! entry on the same tool whose documented semantics let it replace ARC's
//! updated input. Only positions are reported; another entry's content is
//! never printed or run. ARC never reorders hooks.
//!
//! Documented semantics (the hooks pages the closing.md vendor fact table
//! cites, read 2026-11-27):
//! - Claude Code (code.claude.com/docs/en/hooks): "When an event fires, its
//!   matching hooks run in parallel"; `updatedInput` "Replaces the entire
//!   input object"; only decisions have a precedence (`deny` > `defer` >
//!   `ask` > `allow`), not `updatedInput`.
//! - Codex (learn.chatgpt.com/docs/hooks): "Multiple matching command hooks
//!   for the same event are launched concurrently"; no `updatedInput`
//!   precedence is documented.
//! - Cursor (cursor.com/docs/hooks): "All matching hooks from every source
//!   run, and Cursor merges their responses"; for fields other than
//!   permissions and messages "the last response wins".
//!
//! So another entry that matches the same tool (Bash for Claude Code and
//! Codex, Shell for Cursor) can replace ARC's updated input, and an entry
//! whose matcher selects only other tools cannot. As assigned, only entries
//! placed after ARC's are reported.
use super::health::Location;
use crate::hooks::{registry::hook_scan::HookScan, Scope, Vendor};
use arc_ipc::plugins::{health::OverrideWarning, VendorId};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(test)]
use crate::hooks::registry::hook_scan::matches_tool;
#[cfg(test)]
use serde_json::Value;

/// ARC's recognised entry in one vendor settings file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ArcEntry {
    pub(super) settings_file: PathBuf,
    /// 1-based position of ARC's entry in the PreToolUse list.
    pub(super) position: u32,
    /// The hook command exactly as the settings file records it.
    pub(super) command: String,
    pub(super) warnings: Vec<OverrideWarning>,
    /// A Guard (deny) entry, probed through the Guard path.
    pub(super) guard: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Scan {
    /// No settings file, or no ARC entry in it.
    NotInstalled,
    /// The settings file exists but cannot be read as the vendor's JSON.
    Unreadable(PathBuf),
    Installed(ArcEntry),
}

/// The pre-execution key and the shell tool name of the vendor's adapter.
fn vocabulary(vendor: VendorId) -> (&'static str, &'static str) {
    Vendor::from_id(vendor).adapter().hook_vocabulary()
}

/// The vendor's settings file in `location`, as its adapter resolves it.
pub(super) fn settings_file(vendor: VendorId, location: &Location) -> Option<PathBuf> {
    let (scope, workspace) = match location {
        Location::User => (Scope::User, None),
        Location::Project(dir) => (Scope::Workspace, Some(dir.as_path())),
    };
    Vendor::from_id(vendor)
        .adapter()
        .hook_settings(scope, workspace)
        .filter(|path| path.is_absolute())
}

/// Scan one vendor settings file through its adapter. Reads only; never
/// writes or runs.
pub(super) fn scan(vendor: VendorId, settings: &Path) -> Scan {
    match Vendor::from_id(vendor).adapter().scan_hook(settings) {
        HookScan::NotInstalled => Scan::NotInstalled,
        HookScan::Unreadable => Scan::Unreadable(settings.to_path_buf()),
        HookScan::Installed {
            position,
            command,
            overriding,
            guard,
        } => {
            let file = settings.to_string_lossy().into_owned();
            let warnings = overriding
                .into_iter()
                .map(|overriding_position| OverrideWarning {
                    vendor,
                    settings_file: file.clone(),
                    arc_position: position,
                    overriding_position,
                })
                .filter(OverrideWarning::is_valid)
                .collect();
            Scan::Installed(ArcEntry {
                settings_file: settings.to_path_buf(),
                position,
                command,
                warnings,
                guard,
            })
        }
    }
}

/// The warnings `plugins list` reports: user scope, then the working
/// directory's project scope when it names a different file.
pub(super) fn list_warnings(project: Option<&Path>) -> Vec<OverrideWarning> {
    let mut locations = vec![Location::User];
    if let Some(dir) = project {
        locations.push(Location::Project(dir.to_path_buf()));
    }
    let mut seen = Vec::new();
    let mut warnings = Vec::new();
    for vendor in arc_ipc::plugins::switch::SWITCHABLE {
        for location in &locations {
            let Some(path) = settings_file(vendor, location) else {
                continue;
            };
            // HOME and the working directory can name one file through
            // different spellings (e.g. /var and /private/var on macOS), so
            // compare canonical identities while reporting the user's path.
            let identity = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.contains(&identity) {
                continue;
            }
            if let Scan::Installed(entry) = scan(vendor, &path) {
                warnings.extend(entry.warnings);
            }
            seen.push(identity);
        }
    }
    warnings
}

/// The fixed warning template: vendor, settings file, both positions, the
/// consequence and the manual fix. It never quotes the other entry.
pub(super) fn message(warning: &OverrideWarning) -> String {
    let (key, tool) = vocabulary(warning.vendor);
    format!(
        "Warning: {name} settings {file} place {key} entry {other} after ARC's entry {arc} for \
         the {tool} tool. It may replace ARC's command change, so ARC may not handle that tool \
         call. Fix: move ARC's entry after it or remove that hook.",
        name = warning.vendor.display_name(),
        file = warning.settings_file,
        other = warning.overriding_position,
        arc = warning.arc_position,
    )
}

#[cfg(test)]
#[path = "override_scan_tests.rs"]
mod tests;
