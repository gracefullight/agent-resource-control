//! Scoped settings updates with a per-settings installation identity.
#[path = "identity.rs"]
mod identity;
#[path = "lossless_json.rs"]
mod lossless_json;
#[path = "metadata.rs"]
mod metadata;
#[path = "path_guard.rs"]
mod path_guard;
#[path = "transaction.rs"]
pub(crate) mod transaction;

use super::super::{install_notice::transaction::Journal, HookContext, InstallAction, Scope};
use identity::{create_identity, encode_identity, missing, prune, remove_identity, wider};
pub(crate) use identity::{identity_path, read_identity, Identity};
use lossless_json::Settings;
use serde_json::{json, Value};
use std::{
    ffi::{CString, OsStr},
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

const COMMAND_SUFFIX: &str = " hooks run codex # ARC Codex hook";
/// ARC-entry recogniser, read by `plugins` (health, override scan).
pub(crate) const MARKER: &str = "# ARC Codex hook id=";

pub(super) fn configure(
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
) -> Result<(), &'static str> {
    configure_inner(action, scope, workspace, context, || {}, || {}, || {})
}

#[cfg(test)]
#[allow(dead_code)] // The separately compiled Codex fixture uses this checkpoint.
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
            .map_err(|_| "Cannot resolve Codex settings symlink.")?,
        Ok(_) => requested_path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => requested_path,
        Err(_) => return Err("Cannot inspect Codex settings."),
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
            .map_err(|_| "Cannot allocate Codex hook identity.")?,
    };
    let entry = match action {
        InstallAction::Install => Some(hook_entry(context, &id)?),
        InstallAction::Uninstall => None,
    };
    let install = matches!(action, InstallAction::Install);
    if !settings.value.is_object() {
        return Err("Codex settings must be a JSON object.");
    }
    // What this install creates, added to what earlier installs recorded.
    let previous_created = existing_identity
        .as_ref()
        .map_or_else(Vec::new, |identity| identity.created.clone());
    let created = if install {
        wider(previous_created, missing(&settings.value))
    } else {
        previous_created
    };
    let created_file = existing_identity
        .as_ref()
        .is_some_and(|identity| identity.created_file)
        || (install && settings_snapshot.bytes.is_none() && created.len() == identity::PATH.len());
    let root = settings
        .value
        .as_object_mut()
        .ok_or("Codex settings must be a JSON object.")?;
    if !install && !root.contains_key("hooks") {
        remove_identity(&identity_path)?;
        return Ok(());
    }
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("Codex hooks must be a JSON object.")?;
    if !install && !hooks.contains_key("PreToolUse") {
        remove_identity(&identity_path)?;
        return Ok(());
    }
    let pre_tool_use = hooks
        .entry("PreToolUse")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or("Codex PreToolUse hooks must be a JSON array.")?;
    let new_command = entry
        .as_ref()
        .and_then(|entry| entry["hooks"][0]["command"].as_str())
        .map(str::to_owned);
    let mut changed = update_entries(pre_tool_use, entry, known_commands);
    // Uninstall removes the containers ARC's install created once they are
    // empty, and the file it created once nothing is left in it.
    if !install {
        changed |= prune(&mut settings.value, &created);
    }
    let remove_file = !install
        && created_file
        && settings
            .value
            .as_object()
            .is_some_and(|root| root.is_empty());
    let created_identity = existing_identity.is_none() && install;
    let encoded_settings = if changed && !remove_file {
        Some(settings.encode()?)
    } else {
        None
    };
    // One masked window; see the Claude installer and the shared journal.
    let mut journal = Journal::begin(".arc-codex-");
    let result = (|| -> Result<(), &'static str> {
        let mut expected_identity = identity_snapshot.bytes.clone();
        if created_identity {
            let identity = Identity {
                id,
                commands: vec![new_command.clone().unwrap()],
                created,
                created_file,
            };
            let encoded = encode_identity(&identity)?;
            create_identity(&identity_path, &identity)?;
            journal.record(&identity_path, None, Some(&encoded))?;
            expected_identity = Some(encoded);
        } else if changed && install {
            let mut identity = existing_identity.unwrap();
            let command = new_command.unwrap();
            let grew = identity.created != created || identity.created_file != created_file;
            if grew || !identity.commands.contains(&command) {
                if !identity.commands.contains(&command) {
                    identity.commands.push(command);
                }
                identity.created = created;
                identity.created_file = created_file;
                let encoded = encode_identity(&identity)?;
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
                return Err("Codex hook identity changed during the update; review the current settings and retry.");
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
        if remove_file {
            // The file ARC created holds nothing else: remove it, journaled
            // so a later failure restores it.
            identity_snapshot.ensure_current(&identity_path)?;
            settings_snapshot.ensure_current(&path)?;
            guard.check()?;
            fs::remove_file(&path).map_err(|_| "Cannot remove Codex settings.")?;
            journal.record(&path, settings_snapshot.bytes.clone(), None)?;
        }
        if !install {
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
    let owned = settings
        .get("hooks")
        .and_then(|value| value.get("PreToolUse"))
        .and_then(Value::as_array)
        .map_or(0, |groups| {
            groups
                .iter()
                .filter(|group| owned_group(group, known_commands))
                .count()
        });
    if markers == 0 || (markers == 1 && owned == 1) {
        Ok(())
    } else {
        Err("Ambiguous ARC Codex hook: restore its matching hooks.json.arc-codex-id, or review and manually remove the candidate before retrying.")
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
pub(crate) fn owned_group(value: &Value, known_commands: &[String]) -> bool {
    let Some(group) = value.as_object() else {
        return false;
    };
    if group.len() != 2 || group.get("matcher").and_then(Value::as_str) != Some("Bash") {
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
            .is_some_and(|command| known_commands.iter().any(|known| known == command))
}

fn update_entries(
    groups: &mut Vec<Value>,
    entry: Option<Value>,
    known_commands: &[String],
) -> bool {
    match (
        groups
            .iter()
            .position(|group| owned_group(group, known_commands)),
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
            match std::env::var_os("CODEX_HOME").filter(|value| !value.is_empty()) {
                Some(directory) => PathBuf::from(directory),
                None => PathBuf::from(
                    std::env::var_os("HOME")
                        .filter(|value| !value.is_empty())
                        .ok_or("HOME is required for Codex user settings.")?,
                )
                .join(".codex"),
            }
        }
        Scope::Workspace => {
            let workspace = workspace
                .filter(|path| path.is_absolute() && path.is_dir())
                .ok_or("An existing absolute workspace is required.")?;
            workspace.join(".codex")
        }
    };
    if !directory.is_absolute() {
        return Err("Codex hook scope requires an absolute directory.");
    }
    Ok(directory.join("hooks.json"))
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
