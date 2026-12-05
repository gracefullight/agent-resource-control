//! Lane A: `arcctl hooks install cursor --grade guard` (contract D1). It
//! writes an ARC `beforeShellExecution` entry in place of the ARC
//! `preToolUse` rewrite; the default Cursor install is unchanged.
//!
//! The entry goes through the existing Cursor installer transaction (lock,
//! owner record, masked publish and rollback): the installer moves the one
//! ARC-owned entry to the event this entry names, so the user's other hooks
//! are preserved and `hooks uninstall cursor` removes either ARC entry.
//! Cursor documents `beforeShellExecution` with an `allow`/`deny`
//! `permission` response (https://cursor.com/docs/hooks); the entry has no
//! matcher, so every Shell command reaches the Guard.
use super::super::{HookContext, Scope, Vendor};
use serde_json::{json, Map, Value};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

/// The Cursor event the Guard entry is installed under.
pub(crate) const GUARD_EVENT: &str = "beforeShellExecution";
/// The event of the default rewrite entry.
pub(crate) const REWRITE_EVENT: &str = "preToolUse";
/// Every event an ARC-owned Cursor entry may be installed under.
pub(crate) const OWNED_EVENTS: [&str; 2] = [REWRITE_EVENT, GUARD_EVENT];

const SUFFIX: &str = " hooks run cursor --grade guard # ARC_CURSOR_HOOK_V1";

/// The Guard hook command for a shell-quoted executable; the install
/// notice prints it before any write.
pub(crate) fn guard_command(quoted_executable: &str) -> String {
    format!("{quoted_executable}{SUFFIX}")
}

/// The Guard entry exactly as the installer records it.
pub(crate) fn guard_entry(quoted_executable: &str) -> Value {
    json!({ "command": guard_command(quoted_executable) })
}

/// The event an ARC entry belongs under: the Guard entry's own event, and
/// the rewrite event for every other entry (today's default install).
pub(crate) fn event_of(entry: &Value) -> &'static str {
    if owned_guard_entry(entry) {
        GUARD_EVENT
    } else {
        REWRITE_EVENT
    }
}

/// ARC Guard-entry recogniser: exactly `{"command": "'<abs>'<SUFFIX>"}`
/// with a canonical single-quoted absolute path.
pub(crate) fn owned_guard_entry(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    let Some(quoted) = object
        .get("command")
        .and_then(Value::as_str)
        .filter(|_| object.len() == 1)
        .and_then(|command| command.strip_prefix('\''))
        .and_then(|command| command.strip_suffix(&format!("'{SUFFIX}")))
    else {
        return false;
    };
    let path = quoted.replace("'\\''", "'");
    Path::new(&path).is_absolute() && !path.contains('\0') && path.replace('\'', "'\\''") == quoted
}

/// Install `entry` under its own event, replacing the ARC `owner` entry
/// in place there and removing it from the other ARC event. Only an
/// existing array is changed; the default entry's bytes are today's.
pub(super) fn place(
    hooks: &mut Map<String, Value>,
    owner: Option<&Value>,
    entry: &Value,
) -> Result<(), &'static str> {
    let target = event_of(entry);
    for other in OWNED_EVENTS.iter().filter(|event| **event != target) {
        if let Some(entries) = hooks.get_mut(*other).and_then(Value::as_array_mut) {
            entries.retain(|candidate| Some(candidate) != owner);
        }
    }
    let entries = hooks
        .entry(target)
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or(if target == REWRITE_EVENT {
            "Cursor preToolUse hooks must be an array."
        } else {
            "Cursor beforeShellExecution hooks must be an array."
        })?;
    match entries
        .iter_mut()
        .find(|candidate| Some(&**candidate) == owner)
    {
        Some(candidate) => *candidate = entry.clone(),
        None => entries.push(entry.clone()),
    }
    Ok(())
}

/// Remove the ARC `owner` entry from both ARC events (uninstall).
pub(super) fn remove(
    hooks: &mut Map<String, Value>,
    owner: Option<&Value>,
) -> Result<(), &'static str> {
    for event in OWNED_EVENTS {
        match hooks.get_mut(event) {
            Some(Value::Array(entries)) => entries.retain(|candidate| Some(candidate) != owner),
            Some(_) if event == REWRITE_EVENT => {
                return Err("Cursor preToolUse hooks must be an array.")
            }
            _ => {}
        }
    }
    Ok(())
}

/// The installed Guard entry of a Cursor hooks.json: its 1-based position
/// in `hooks.beforeShellExecution` and its command, read by `plugins
/// health`.
pub(crate) fn installed(bytes: &[u8]) -> Option<(u32, String)> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let entries = value.get("hooks")?.get(GUARD_EVENT)?.as_array()?;
    let (index, entry) = entries
        .iter()
        .enumerate()
        .find(|(_, entry)| owned_guard_entry(entry))?;
    let command = entry.get("command")?.as_str()?.to_owned();
    Some((u32::try_from(index + 1).ok()?, command))
}

pub(crate) fn configure(
    scope: Scope,
    workspace: Option<PathBuf>,
    context: &HookContext,
) -> ExitCode {
    match super::installer::configure_guard(scope, workspace.as_deref(), context) {
        Ok(()) => {
            super::super::install_notice::installed(Vendor::Cursor, scope, workspace.as_deref());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_entry_is_recognised_and_routes_to_its_own_event() {
        let entry = guard_entry("'/tmp/arc ctl'");
        assert!(owned_guard_entry(&entry));
        assert_eq!(event_of(&entry), GUARD_EVENT);
        let quoted = guard_entry("'/tmp/it'\\''s/arcctl'");
        assert!(owned_guard_entry(&quoted), "{quoted}");
        let default = json!({
            "command": "'/tmp/arcctl' hooks run cursor # ARC_CURSOR_HOOK_V1",
            "matcher": "^Shell$"
        });
        assert!(!owned_guard_entry(&default));
        assert_eq!(event_of(&default), REWRITE_EVENT);
        for other in [
            json!({"command": "'relative' hooks run cursor --grade guard # ARC_CURSOR_HOOK_V1"}),
            json!({"command": guard_command("'/tmp/arcctl'"), "matcher": "x"}),
            json!({"command": "/tmp/arcctl hooks run cursor --grade guard # ARC_CURSOR_HOOK_V1"}),
            json!("string"),
        ] {
            assert!(!owned_guard_entry(&other), "{other}");
        }
    }
}
