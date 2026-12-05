//! Vendor-neutral installer for JSON hook settings.
//!
//! A vendor adapter supplies a [`JsonHookSpec`] (its wire id, command text,
//! marker, entry path and entry shape) and an absolute settings path; this
//! module owns everything else. It changes only ARC's own entry: the entry is
//! matched through an identity sidecar `<settings>.arc-<id>-id` (never by
//! command text alone), an ambiguous marked candidate is refused, and a
//! settings symlink is followed. The update runs under `<settings>.arc-<id>-lock`,
//! publishes through `.arc-<id>-<random>.tmp`, and journals the settings and
//! the sidecar in one signal-masked window that rolls back on failure.
//!
//! The document is re-encoded as two-space pretty JSON with number lexemes
//! preserved; serde_json orders object keys, so a settings file that is not
//! already in that form is normalised on its first write.
#[path = "json_hooks/candidates.rs"]
mod candidates;
#[path = "json_hooks/identity.rs"]
mod identity;
#[path = "json_hooks/installer.rs"]
mod installer;
#[path = "json_hooks/lossless_json.rs"]
mod lossless_json;
#[path = "json_hooks/metadata.rs"]
mod metadata;
#[path = "json_hooks/path_guard.rs"]
mod path_guard;
#[path = "json_hooks/transaction.rs"]
mod transaction;

use super::{HookContext, InstallAction};
use serde_json::Value;
use std::path::Path;

// The adapter-facing API; consumed by the per-vendor adapters.
#[allow(unused_imports)]
pub(crate) use candidates::{installed_command, owned_entry};
#[allow(unused_imports)]
pub(crate) use identity::{hook_command, identity_path, read_identity, Identity};

pub(crate) struct JsonHookSpec {
    /// Wire id, e.g. "qwen-code"; used in the sidecar names `.arc-<id>-id`,
    /// `.arc-<id>-lock`, temp `.arc-<id>-<random>.tmp`.
    pub(crate) id: &'static str,
    /// Hook command suffix after the quoted arcctl path, e.g.
    /// " hooks run qwen-code # ARC Qwen Code hook"; the installed command is
    /// `'<arcctl>'{suffix} id=<32 hex>`.
    pub(crate) command_suffix: &'static str,
    /// Marker recognised in any string (ambiguity check), e.g.
    /// "# ARC Qwen Code hook id=".
    pub(crate) marker: &'static str,
    /// JSON object path to the entry array, e.g. `&["hooks", "PreToolUse"]`.
    pub(crate) entries_path: &'static [&'static str],
    /// The ARC entry for one installed hook command (the vendor's documented
    /// entry shape).
    pub(crate) entry: fn(command: &str) -> Value,
}

/// Install or uninstall ARC's entry in the absolute `settings` file.
pub(crate) fn configure(
    spec: &JsonHookSpec,
    action: InstallAction,
    settings: &Path,
    context: &HookContext,
) -> Result<(), &'static str> {
    installer::configure_inner(spec, action, settings, context, || {}, || {}, || {})
}

#[cfg(test)]
pub(crate) fn configure_with_checkpoint(
    spec: &JsonHookSpec,
    action: InstallAction,
    settings: &Path,
    context: &HookContext,
    on_contention: impl FnOnce(),
    checkpoint: impl FnOnce(),
    before_replace: impl FnOnce(),
) -> Result<(), &'static str> {
    installer::configure_inner(
        spec,
        action,
        settings,
        context,
        on_contention,
        checkpoint,
        before_replace,
    )
}

#[cfg(test)]
#[path = "json_hooks/tests.rs"]
mod tests;
