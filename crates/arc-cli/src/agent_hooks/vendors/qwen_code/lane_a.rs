//! Lane A's shared pieces for its three JSON-hook adapters: Qwen Code
//! (`super`), Grok Build and Antigravity. Every install goes through the
//! shared `json_hooks` installer: identity sidecar, lock, journal, rollback
//! and ambiguity refusal. This module adds only the facts the three share:
//! the process kill switches, the managed rewrite with its event key, the
//! notice facts, the read-only scan, and the post-uninstall prune of a
//! container that only ARC owns.
use super::super::super::super::{
    event_key, install_notice,
    json_hooks::{self, JsonHookSpec},
    rewrite_literal, HookContext, InstallAction, Scope, Vendor, VerifiedSurface,
};
use super::super::super::{
    hook_scan::{self, HookScan},
    InstallError, NoticeFacts, NoticeRequest,
};
use serde_json::{value::RawValue, Value};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::{fs::OpenOptionsExt, io::AsRawFd},
    path::{Path, PathBuf},
};

/// Whether this hook process must pass every event through: ARC's global
/// switch, the vendor's own switch variable, or a remote session, exactly
/// as the Codex adapter reads them.
pub(crate) fn disabled(vendor_switch: &str) -> bool {
    let on = |name: &str| std::env::var_os(name).as_deref() == Some(OsStr::new("1"));
    on("ARC_HOOKS_DISABLED") || on(vendor_switch) || std::env::var_os("SSH_CONNECTION").is_some()
}

/// The user's HOME, which must be set and absolute.
pub(crate) fn home() -> Result<PathBuf, &'static str> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("An absolute HOME is required for the user scope.")
}

/// The directory a workspace-scope install writes under.
pub(crate) fn workspace_root(workspace: Option<&Path>) -> Result<&Path, &'static str> {
    workspace
        .filter(|path| path.is_absolute() && path.is_dir())
        .ok_or("An existing absolute workspace is required.")
}

/// The user-scope or workspace-scope settings path: `user` under HOME (or
/// an override directory), `project` under the workspace.
pub(crate) fn settings_path(
    scope: Scope,
    workspace: Option<&Path>,
    user: impl FnOnce() -> Result<PathBuf, &'static str>,
    project: &str,
) -> Result<PathBuf, InstallError> {
    let path = match scope {
        Scope::User if workspace.is_some() => {
            return Err("A workspace is only valid for workspace scope.".into())
        }
        Scope::User => user()?,
        Scope::Workspace => workspace_root(workspace)?.join(project),
    };
    if !path.is_absolute() {
        return Err("The vendor hook settings path must be absolute.".into());
    }
    Ok(path)
}

/// The managed command for a governed `command`, naming the event `identity`
/// (a view carrying the vendor's ids as `session_id` and `tool_use_id`) under
/// the adapter's domain tag; `None` passes the call through unchanged.
pub(crate) fn managed(
    tag: &str,
    identity: &Value,
    command: &str,
    context: &HookContext,
    surface: Option<&VerifiedSurface>,
) -> Option<String> {
    let rewritten = rewrite_literal(command, context, surface)?;
    Some(event_key::keyed(tag, identity, command, rewritten))
}

/// The two ids of an event tuple as the shared event key reads them.
pub(crate) fn identity(session: Option<&str>, tool_call: Option<String>) -> Value {
    let mut view = serde_json::Map::new();
    if let Some(session) = session {
        view.insert("session_id".into(), Value::String(session.to_owned()));
    }
    if let Some(tool_call) = tool_call {
        view.insert("tool_use_id".into(), Value::String(tool_call));
    }
    Value::Object(view)
}

/// The notice facts of one `json_hooks` install into `settings`.
pub(crate) fn notice(
    spec: &JsonHookSpec,
    settings: PathBuf,
    role: &'static str,
    request: &NoticeRequest<'_>,
    see: &'static str,
    change: &'static str,
) -> NoticeFacts {
    let path = install_notice::resolved(settings);
    let identity = json_hooks::identity_path(spec, &path);
    let id = install_notice::recorded_id(&identity, |bytes| {
        json_hooks::read_identity(spec, Some(bytes))
            .ok()
            .flatten()
            .map(|identity| identity.id)
    });
    let lock = install_notice::sibling(&path, &format!(".arc-{}-lock", spec.id));
    let temporary = path.with_file_name(format!(".arc-{}-<random>.tmp", spec.id));
    NoticeFacts {
        files: vec![
            (path, role),
            (identity, "ARC identity sidecar"),
            (lock, "ARC lock sidecar, kept"),
            (temporary, "temporary, removed before exit"),
        ],
        command: json_hooks::hook_command(spec, request.executable, &id),
        also: None,
        see,
        change,
        block: None,
    }
}

/// Install or uninstall through the shared installer, then print the one
/// result line of a successful install.
pub(crate) fn configure(
    vendor: Vendor,
    spec: &JsonHookSpec,
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    settings: &Path,
    context: &HookContext,
) -> Result<(), InstallError> {
    json_hooks::configure(spec, action, settings, context)?;
    if matches!(action, InstallAction::Install) {
        install_notice::installed(vendor, scope, workspace);
    }
    Ok(())
}

/// ARC's entry in `settings` and the later entries on the same shell tool
/// (any of `tools`, the vendor's runtime name and its documented aliases).
/// Reads only; the identity sidecar decides ownership as the installer does.
pub(crate) fn scan(spec: &JsonHookSpec, settings: &Path, tools: &[&str]) -> HookScan {
    let resolved = fs::canonicalize(settings).unwrap_or_else(|_| settings.to_path_buf());
    let bytes = match hook_scan::read(&resolved) {
        Ok(None) => return HookScan::NotInstalled,
        Ok(Some(bytes)) => bytes,
        Err(_) => return HookScan::Unreadable,
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return HookScan::Unreadable;
    };
    let Some(entries) = spec
        .entries_path
        .iter()
        .try_fold(&value, |node, key| node.get(*key))
        .and_then(Value::as_array)
    else {
        return HookScan::NotInstalled;
    };
    let Some((position, command)) = json_hooks::installed_command(spec, &resolved) else {
        return HookScan::NotInstalled;
    };
    let index = usize::try_from(position).unwrap_or(usize::MAX);
    HookScan::Installed {
        position,
        command,
        overriding: entries
            .iter()
            .enumerate()
            .skip(index)
            .filter(|(_, entry)| {
                tools
                    .iter()
                    .any(|tool| hook_scan::matches_tool(entry.get("matcher"), tool))
            })
            .filter_map(|(i, _)| u32::try_from(i + 1).ok())
            .collect(),
        guard: false,
    }
}

/// After an uninstall, remove the top-level key `owned` of `settings` when
/// its value is exactly `skeleton` (the empty container ARC's install
/// created), keeping every other value's bytes; remove the file when
/// nothing else is left. Runs under the installer's lock sidecar. A file
/// without that key, or with anything in it, is left as the installer left
/// it.
pub(crate) fn prune(
    spec: &JsonHookSpec,
    settings: &Path,
    owned: &str,
    skeleton: &Value,
) -> Result<(), InstallError> {
    let path = match fs::symlink_metadata(settings) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::canonicalize(settings)
            .map_err(|_| "Cannot resolve the vendor hook settings symlink.")?,
        Ok(_) => settings.to_path_buf(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("Cannot inspect the vendor hook settings.".into()),
    };
    let lock = Lock::acquire(&path, spec.id)?;
    let Ok(bytes) = fs::read(&path) else {
        return Ok(());
    };
    let Ok(mut document) = serde_json::from_slice::<BTreeMap<String, Box<RawValue>>>(&bytes) else {
        return Ok(());
    };
    let empty = document
        .get(owned)
        .and_then(|raw| serde_json::from_str::<Value>(raw.get()).ok())
        .is_some_and(|value| value == *skeleton);
    if !empty {
        return Ok(());
    }
    document.remove(owned);
    let result = if document.is_empty() {
        fs::remove_file(&path).map_err(|_| "Cannot remove the vendor hook settings.")
    } else {
        let mut encoded = serde_json::to_string_pretty(&document)
            .map_err(|_| "Cannot encode the vendor hook settings.")?
            .into_bytes();
        encoded.push(b'\n');
        publish(&path, spec.id, &encoded)
    };
    drop(lock);
    Ok(result?)
}

/// Replace `path` with `bytes` through a same-directory temporary, keeping
/// the file's permission bits.
fn publish(path: &Path, id: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let parent = path.parent().ok_or("Invalid vendor hook settings path.")?;
    let random = arc_core::process_identity::random_job_id()
        .map_err(|_| "Cannot allocate a vendor hook temporary name.")?;
    let temporary = parent.join(format!(".arc-{id}-{random}.tmp"));
    let mode = fs::metadata(path)
        .map(|metadata| std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()))
        .unwrap_or(0o600);
    let written = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode & 0o7777)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
        return Err("Cannot write the vendor hook settings.");
    }
    Ok(())
}

/// The installer's lock sidecar `<settings>.arc-<id>-lock`, held exclusively.
struct Lock(fs::File);

impl Lock {
    fn acquire(path: &Path, id: &str) -> Result<Self, &'static str> {
        let mut name = path.as_os_str().to_os_string();
        name.push(format!(".arc-{id}-lock"));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(PathBuf::from(name))
            .map_err(|_| "Cannot open the vendor hook settings lock.")?;
        // SAFETY: the descriptor is open and owned by `file`.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err("Cannot lock the vendor hook settings.");
        }
        Ok(Self(file))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: the descriptor is open and owned by `self.0`.
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

/// The original raw tool input under `key` of the event `bytes`, with only
/// `command` replaced, as one raw JSON object: every other field keeps its
/// exact lexeme (the shared `event::restored_input` for vendors whose input
/// key is not `tool_input`).
pub(crate) fn restored_input(bytes: &[u8], key: &str, command: &str) -> Option<Box<RawValue>> {
    let event: BTreeMap<String, Box<RawValue>> = serde_json::from_slice(bytes).ok()?;
    let mut input: BTreeMap<String, Box<RawValue>> =
        serde_json::from_str(event.get(key)?.get()).ok()?;
    input.insert(
        "command".into(),
        RawValue::from_string(serde_json::to_string(command).ok()?).ok()?,
    );
    RawValue::from_string(serde_json::to_string(&input).ok()?).ok()
}

/// A `hookSpecificOutput.updatedInput` answer whose raw input keeps every
/// original lexeme (`json!` would re-encode it through `Value`).
#[derive(serde::Serialize)]
pub(crate) struct Specific {
    #[serde(rename = "hookSpecificOutput")]
    pub(crate) specific: SpecificInput,
}

#[derive(serde::Serialize)]
pub(crate) struct SpecificInput {
    #[serde(rename = "hookEventName")]
    pub(crate) event: &'static str,
    #[serde(rename = "permissionDecision", skip_serializing_if = "Option::is_none")]
    pub(crate) decision: Option<&'static str>,
    #[serde(
        rename = "permissionDecisionReason",
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) reason: Option<&'static str>,
    #[serde(rename = "updatedInput")]
    pub(crate) input: Box<RawValue>,
}
