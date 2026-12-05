//! Scoped settings updates with a per-settings installation identity.
#[path = "identity.rs"]
pub(crate) mod identity;
#[path = "lossless_json.rs"]
mod lossless_json;
#[path = "metadata.rs"]
mod metadata;
#[path = "path_guard.rs"]
mod path_guard;
#[path = "transaction.rs"]
pub(crate) mod transaction;

use super::super::{install_notice::transaction::Journal, HookContext, InstallAction, Scope};
use identity::{
    create_identity, encode_identity, identity_path, read_identity, remove_identity, Identity,
};
use lossless_json::Settings;
use serde_json::{json, Value};
use std::{
    ffi::{CString, OsStr},
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

const COMMAND_SUFFIX: &str = " hooks run claude # ARC Claude Code hook";
/// ARC-entry recogniser, read by `plugins` (health, override scan).
pub(crate) const MARKER: &str = "# ARC Claude Code hook id=";
const EVENTS: [&str; 3] = ["PreToolUse", "SessionStart", "SessionEnd"];

pub(super) fn configure(
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
) -> Result<(), &'static str> {
    configure_inner(action, scope, workspace, context, || {}, || {}, || {})
}

#[cfg(test)]
#[allow(dead_code)] // The separately compiled Claude fixture uses this checkpoint.
pub(super) fn configure_with_checkpoint(
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
    on_contention: impl FnOnce(),
    checkpoint: impl FnOnce(),
    before_replace: impl FnOnce(),
) -> Result<(), &'static str> {
    configure_inner(
        action,
        scope,
        workspace,
        context,
        on_contention,
        checkpoint,
        before_replace,
    )
}

fn configure_inner(
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
    on_contention: impl FnOnce(),
    checkpoint: impl FnOnce(),
    before_replace: impl FnOnce(),
) -> Result<(), &'static str> {
    let requested_path = settings_path(scope, workspace)?;
    let guard = path_guard::Guard::capture(&requested_path)?;
    // Follow an existing settings symlink instead of replacing it when the
    // temporary file is renamed over the settings target.
    let path = match fs::symlink_metadata(&requested_path) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::canonicalize(&requested_path)
            .map_err(|_| "Cannot resolve Claude settings symlink.")?,
        Ok(_) => requested_path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => requested_path,
        Err(_) => return Err("Cannot inspect Claude settings."),
    };
    let _lock = transaction::Lock::acquire(&path, on_contention)?;
    let identity_path = identity_path(&path);
    let identity_snapshot = transaction::Snapshot::read(&identity_path)?;
    let existing_identity = read_identity(identity_snapshot.bytes.as_deref())?;
    let settings_snapshot = transaction::Snapshot::read(&path)?;
    let mut settings = Settings::parse(settings_snapshot.bytes.as_deref().unwrap_or(b"{}"))?;
    checkpoint();
    let known_commands = existing_identity
        .as_ref()
        .map_or(&[][..], |identity| identity.commands.as_slice());
    reject_unknown_candidates(&settings.value, known_commands)?;
    settings_snapshot.ensure_current(&path)?;
    identity_snapshot.ensure_current(&identity_path)?;
    guard.check()?;
    if existing_identity.is_none() && matches!(action, InstallAction::Uninstall) {
        return Ok(());
    }
    let id = match existing_identity.as_ref() {
        Some(identity) => identity.id.clone(),
        None => arc_core::process_identity::random_job_id()
            .map_err(|_| "Cannot allocate Claude hook identity.")?,
    };
    let entry = match action {
        InstallAction::Install => Some(hook_entry(context, &id)?),
        InstallAction::Uninstall => None,
    };
    let root = settings
        .value
        .as_object_mut()
        .ok_or("Claude settings must be a JSON object.")?;
    if matches!(action, InstallAction::Uninstall) && !root.contains_key("hooks") {
        remove_identity(&identity_path)?;
        return Ok(());
    }
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("Claude hooks must be a JSON object.")?;
    let new_command = entry
        .as_ref()
        .and_then(|entry| entry["hooks"][0]["command"].as_str())
        .map(str::to_owned);
    let new_commands = new_command.as_ref().map(|command| {
        vec![
            command.clone(),
            format!("{command} event=SessionStart"),
            format!("{command} event=SessionEnd"),
        ]
    });
    let mut created_events = existing_identity
        .as_ref()
        .map_or_else(Vec::new, |identity| identity.created_events.clone());
    let mut changed = false;
    for event_name in EVENTS {
        if !hooks.contains_key(event_name) {
            if matches!(action, InstallAction::Uninstall) {
                continue;
            }
            if event_name != "PreToolUse" && !created_events.iter().any(|name| name == event_name) {
                created_events.push(event_name.to_owned());
            }
        }
        let groups = hooks
            .entry(event_name)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or("Claude event hooks must be a JSON array.")?;
        let event_entry = entry.as_ref().map(|entry| {
            if event_name == "PreToolUse" {
                entry.clone()
            } else {
                let command = format!(
                    "{} event={event_name}",
                    entry["hooks"][0]["command"]
                        .as_str()
                        .expect("generated command")
                );
                json!({"hooks": [{"type":"command", "command":command}]})
            }
        });
        changed |= update_entries(groups, event_entry, known_commands, event_name);
        if matches!(action, InstallAction::Uninstall)
            && created_events.iter().any(|name| name == event_name)
            && groups.is_empty()
        {
            hooks.remove(event_name);
            changed = true;
        }
    }
    let created_identity = existing_identity.is_none() && matches!(action, InstallAction::Install);
    let encoded_settings = if changed {
        Some(settings.encode()?)
    } else {
        None
    };
    // Every write below is inside one masked window. A failure, a failed
    // read-back or SIGINT/SIGTERM restores the settings file and the
    // identity sidecar together to their earlier consistent pair, which
    // keeps a later retry safe.
    let mut journal = Journal::begin(".arc-claude-");
    let result = (|| -> Result<(), &'static str> {
        let mut expected_identity = identity_snapshot.bytes.clone();
        if created_identity {
            let identity = Identity {
                id,
                commands: new_commands.clone().unwrap(),
                created_events,
            };
            let encoded = encode_identity(&identity)?;
            create_identity(&identity_path, &identity)?;
            journal.record(&identity_path, None, Some(&encoded))?;
            expected_identity = Some(encoded);
        } else if changed && matches!(action, InstallAction::Install) {
            let mut identity = existing_identity.unwrap();
            identity.created_events = created_events;
            for command in new_commands.unwrap() {
                if !identity.commands.contains(&command) {
                    identity.commands.push(command);
                }
            }
            let encoded = encode_identity(&identity)?;
            if identity_snapshot.bytes.as_deref() != Some(encoded.as_slice()) {
                journal.publish(
                    &identity_path,
                    identity_snapshot.bytes.clone(),
                    &encoded,
                    || identity_snapshot.write(&identity_path, &encoded),
                )?;
                expected_identity = Some(encoded);
            }
        }
        if let Some(encoded_settings) = &encoded_settings {
            let committed_identity = transaction::Snapshot::read(&identity_path)?;
            if committed_identity.bytes != expected_identity {
                return Err("Claude hook identity changed during the update; review the current settings and retry.");
            }
            // Journaled before publication: an error after the new bytes
            // are in place (a failed cleanup) still restores the previous
            // settings.
            journal.publish(
                &path,
                settings_snapshot.bytes.clone(),
                encoded_settings,
                || {
                    settings_snapshot.write_with(&path, encoded_settings, || {
                        before_replace();
                        guard.check()?;
                        committed_identity.ensure_current(&identity_path)
                    })
                },
            )?;
        }
        if matches!(action, InstallAction::Uninstall) {
            identity_snapshot.ensure_current(&identity_path)?;
            remove_identity(&identity_path)?;
            journal.record(&identity_path, identity_snapshot.bytes.clone(), None)?;
        }
        Ok(())
    })();
    journal.finish(result)
}

fn reject_unknown_candidates(
    settings: &Value,
    known_commands: &[String],
) -> Result<(), &'static str> {
    // Inspect every value, not just the matcher ARC writes. A marked entry
    // elsewhere may be a moved hook or a user-authored copy; neither is ours
    // to delete or update by command text alone.
    let markers = marker_count(settings);
    let hooks = settings.get("hooks").and_then(Value::as_object);
    let mut owned = 0;
    for event_name in EVENTS {
        let count = hooks
            .and_then(|hooks| hooks.get(event_name))
            .and_then(Value::as_array)
            .map_or(0, |groups| {
                groups
                    .iter()
                    .filter(|group| owned_group(group, known_commands, event_name))
                    .count()
            });
        if count > 1 {
            return Err("Ambiguous ARC Claude hook: restore its matching settings.json.arc-claude-id, or review and manually remove the candidate before retrying.");
        }
        owned += count;
    }
    if markers == owned {
        Ok(())
    } else {
        Err("Ambiguous ARC Claude hook: restore its matching settings.json.arc-claude-id, or review and manually remove the candidate before retrying.")
    }
}

fn marker_count(value: &Value) -> usize {
    match value {
        Value::Array(values) => values.iter().map(marker_count).sum(),
        Value::Object(values) => values
            .iter()
            .map(|(key, value)| markers_in_text(key) + marker_count(value))
            .sum(),
        Value::String(text) => markers_in_text(text),
        _ => 0,
    }
}

fn markers_in_text(text: &str) -> usize {
    // A string is one candidate even if its executable path also contains
    // marker-like text. Inspect every occurrence within the string. Text
    // appended to the identity is still part of the shell comment: it must
    // not hide an otherwise active hook, even without a sidecar or when its
    // executable moved.
    usize::from(text.match_indices(MARKER).any(|(index, _)| {
        let tail = &text[index + MARKER.len()..];
        tail.get(..32).is_some_and(valid_id)
    }))
}

fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// ARC-entry recogniser, read by `plugins` (health, override scan).
pub(crate) fn owned_group(value: &Value, known_commands: &[String], event_name: &str) -> bool {
    let Some(group) = value.as_object() else {
        return false;
    };
    if (event_name == "PreToolUse"
        && (group.len() != 2 || group.get("matcher").and_then(Value::as_str) != Some("Bash")))
        || (event_name != "PreToolUse" && group.len() != 1)
    {
        return false;
    }
    let Some(handlers) = group.get("hooks").and_then(Value::as_array) else {
        return false;
    };
    let [handler] = handlers.as_slice() else {
        return false;
    };
    let Some(handler) = handler.as_object() else {
        return false;
    };
    handler.len() == 2
        && handler.get("type").and_then(Value::as_str) == Some("command")
        && handler
            .get("command")
            .and_then(Value::as_str)
            .is_some_and(|command| {
                let event_matches = match event_name {
                    "SessionStart" => command.ends_with(" event=SessionStart"),
                    "SessionEnd" => command.ends_with(" event=SessionEnd"),
                    "PreToolUse" => {
                        !command.ends_with(" event=SessionStart")
                            && !command.ends_with(" event=SessionEnd")
                    }
                    _ => false,
                };
                event_matches && known_commands.iter().any(|known| known == command)
            })
}

fn update_entries(
    groups: &mut Vec<Value>,
    entry: Option<Value>,
    known_commands: &[String],
    event_name: &str,
) -> bool {
    match (
        groups
            .iter()
            .position(|group| owned_group(group, known_commands, event_name)),
        entry,
    ) {
        (Some(index), Some(entry)) if groups[index] != entry => {
            groups[index] = entry;
            true
        }
        (Some(_), Some(_)) | (None, None) => false,
        (Some(index), None) => {
            groups.remove(index);
            true
        }
        (None, Some(entry)) => {
            groups.push(entry);
            true
        }
    }
}

pub(crate) fn settings_path(
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<PathBuf, &'static str> {
    let directory = match scope {
        Scope::User => {
            if workspace.is_some() {
                return Err("A workspace is only valid for workspace scope.");
            }
            match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|value| !value.is_empty()) {
                Some(directory) => PathBuf::from(directory),
                None => PathBuf::from(
                    std::env::var_os("HOME")
                        .filter(|value| !value.is_empty())
                        .ok_or("HOME is required for Claude user settings.")?,
                )
                .join(".claude"),
            }
        }
        Scope::Workspace => {
            let workspace = workspace
                .filter(|path| path.is_absolute() && path.is_dir())
                .ok_or("An existing absolute workspace is required.")?;
            workspace.join(".claude")
        }
    };
    Ok(directory.join("settings.json"))
}

fn hook_entry(context: &HookContext, id: &str) -> Result<Value, &'static str> {
    let executable = context
        .executable
        .as_deref()
        .filter(|path| path.is_absolute() && executable_file(path))
        .and_then(Path::to_str)
        .ok_or("An available absolute arcctl executable is required.")?;
    let quoted = format!("'{}'", executable.replace('\'', "'\\''"));
    Ok(json!({
        "matcher": "Bash",
        "hooks": [{
            "type": "command",
            "command": hook_command(&quoted, id),
        }],
    }))
}

/// The PreToolUse hook command for a shell-quoted executable; the install
/// notice prints it before any write.
pub(crate) fn hook_command(quoted_executable: &str, id: &str) -> String {
    format!("{quoted_executable}{COMMAND_SUFFIX} id={id}")
}

fn executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(path) = CString::new(OsStr::new(path).as_bytes()) else {
        return false;
    };
    // SAFETY: path is a live, NUL-terminated C string.
    unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 }
}
