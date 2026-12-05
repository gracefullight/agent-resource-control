//! Lane C: the shared generated-extension writer of the Pi and OpenCode
//! adapters (contract `.arc-verify/phase-2-vendor-adapters/contract.md`).
//!
//! Both vendors load a TypeScript module from a documented directory
//! instead of reading a JSON hook list, so ARC's install writes one file it
//! owns into that directory and changes nothing else:
//!
//! - Pi auto-discovers `~/.pi/agent/extensions/*.ts` and
//!   `<p>/.pi/extensions/*.ts` (docs.pi.dev/latest/extensions).
//! - OpenCode loads `.ts` files under `~/.config/opencode/plugins/` and
//!   `<p>/.opencode/plugins/` (opencode.ai/docs/plugins,
//!   opencode.ai/v2/docs/build/plugins).
//!
//! The generated file starts with an ARC-owned header naming its Undo
//! command and a marker line recording the hook command and the
//! directories the install created. It embeds the installed arcctl path and
//! calls `arcctl hooks run <vendor>` for each shell tool call; a missing
//! arcctl, a failed run or an invalid answer fails open with one stderr
//! line. A fresh file is published with a no-clobber link from a private
//! temporary, so a user's file at the same path is never replaced;
//! uninstall removes the file and then only the directories its install
//! created that are still empty, so the tree returns to its original bytes.
use super::super::super::super::{
    event_key, registry::hook_scan::HookScan, rewrite_literal, HookContext, InstallAction, Scope,
    VerifiedSurface,
};
use arc_ipc::plugins::VendorId;
use serde_json::{json, Value};
use std::{
    ffi::CString,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// The first header line's prefix; a file without it is not ARC's.
const OWNED: &str = "// ARC-owned ";
/// The marker line: `// arc-extension-v1 {"vendor":..,"command":..,"created":[..]}`.
const MARKER: &str = "// arc-extension-v1 ";
const RUNTIME: &str = include_str!("extension/runtime.js");

const NOT_OURS: &str = "A file ARC did not write is at the extension path; nothing was changed. Move or rename it, then retry.";
const NO_ARCCTL: &str = "An available absolute arcctl executable is required.";
const NO_HOME: &str = "HOME is required for the vendor's user extensions.";
const NO_WORKSPACE: &str = "An existing absolute workspace is required.";
const WRITE_FAILED: &str =
    "Cannot write the ARC extension file; nothing was installed. Check the directory permissions, then retry.";
const REMOVE_FAILED: &str =
    "Cannot remove the ARC extension file; check its directory permissions, then retry.";

/// One vendor's generated extension.
pub(crate) struct ExtensionSpec {
    pub(crate) vendor: VendorId,
    /// The ARC-owned file name inside the extension directory.
    pub(crate) file_name: &'static str,
    /// The user-scope directory, relative to HOME.
    pub(crate) user_dir: &'static str,
    /// The workspace-scope directory, relative to the workspace.
    pub(crate) workspace_dir: &'static str,
    /// The vendor's event name and shell tool name on the hook wire.
    pub(crate) event: &'static str,
    pub(crate) tool: &'static str,
    /// The vendor module, appended after the shared runtime.
    pub(crate) body: &'static str,
    /// `ARC_HOOKS_<VENDOR>_DISABLED`.
    pub(crate) disabled: &'static str,
}

/// The ARC-owned file of `spec` in `scope`.
pub(crate) fn path(
    spec: &ExtensionSpec,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<PathBuf, &'static str> {
    Ok(match scope {
        Scope::User => {
            if workspace.is_some() {
                return Err("A workspace is only valid for workspace scope.");
            }
            PathBuf::from(
                std::env::var_os("HOME")
                    .filter(|home| !home.is_empty())
                    .ok_or(NO_HOME)?,
            )
            .join(spec.user_dir)
        }
        Scope::Workspace => workspace
            .filter(|dir| dir.is_absolute() && dir.is_dir())
            .ok_or(NO_WORKSPACE)?
            .join(spec.workspace_dir),
    }
    .join(spec.file_name))
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// The hook command the generated file runs, as a shell would run it.
pub(crate) fn hook_command(spec: &ExtensionSpec, quoted_executable: &str) -> String {
    format!("{quoted_executable} hooks run {}", spec.vendor.as_str())
}

/// The Undo command the header names.
pub(crate) fn undo(spec: &ExtensionSpec, scope: Scope, workspace: Option<&Path>) -> String {
    let scope = match (scope, workspace) {
        (Scope::Workspace, Some(dir)) => {
            format!(
                "workspace --workspace {}",
                quote(&dir.display().to_string())
            )
        }
        _ => "user".to_owned(),
    };
    format!(
        "arcctl hooks uninstall {} --scope {scope}",
        spec.vendor.as_str()
    )
}

/// The generated file's bytes.
pub(crate) fn render(
    spec: &ExtensionSpec,
    scope: Scope,
    workspace: Option<&Path>,
    executable: &str,
    created: &[String],
) -> String {
    let id = spec.vendor.as_str();
    let marker = json!({
        "vendor": id,
        "command": hook_command(spec, &quote(executable)),
        "created": created,
    });
    let scope_name = match scope {
        Scope::User => "user",
        Scope::Workspace => "workspace",
    };
    format!(
        "{OWNED}{name} extension, written by `arcctl hooks install {id}`. Do not edit; ARC replaces or removes this file.\n\
         // Undo: {undo}\n\
         {MARKER}{marker}\n\
         const ARC_ARCCTL = {arcctl};\n\
         const ARC_VENDOR = {vendor};\n\
         const ARC_PLUGIN_ID = {plugin};\n\
         {RUNTIME}\n{body}",
        name = spec.vendor.display_name(),
        undo = undo(spec, scope, workspace),
        arcctl = json!(executable),
        vendor = json!(id),
        plugin = json!(format!("arc-{id}-{scope_name}")),
        body = spec.body,
    )
}

/// The marker record of an ARC-owned file of `spec`, or `None`.
pub(crate) fn marker(spec: &ExtensionSpec, bytes: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    if !lines.next()?.starts_with(OWNED) || !lines.next()?.starts_with("// Undo: ") {
        return None;
    }
    let record: Value = serde_json::from_str(lines.next()?.strip_prefix(MARKER)?).ok()?;
    (record["vendor"] == spec.vendor.as_str()
        && record["command"].is_string()
        && record["created"].is_array())
    .then_some(record)
}

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn executable(context: &HookContext) -> Result<&str, &'static str> {
    let path = context
        .executable
        .as_deref()
        .filter(|path| path.is_absolute() && path.is_file())
        .ok_or(NO_ARCCTL)?;
    let c = CString::new(path.as_os_str().as_bytes()).map_err(|_| NO_ARCCTL)?;
    // SAFETY: the NUL-terminated path lives through the call.
    if unsafe { libc::access(c.as_ptr(), libc::X_OK) } != 0 {
        return Err(NO_ARCCTL);
    }
    path.to_str().ok_or(NO_ARCCTL)
}

/// Install or uninstall `spec`'s file in `scope`.
pub(crate) fn configure(
    spec: &ExtensionSpec,
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
) -> Result<(), &'static str> {
    let target = path(spec, scope, workspace)?;
    let existing = read(&target).map_err(|_| WRITE_FAILED)?;
    let record = match &existing {
        Some(bytes) => Some(marker(spec, bytes).ok_or(NOT_OURS)?),
        None => None,
    };
    match action {
        InstallAction::Uninstall => {
            let Some(record) = record else { return Ok(()) };
            fs::remove_file(&target).map_err(|_| REMOVE_FAILED)?;
            remove_created(&created(&record));
            Ok(())
        }
        InstallAction::Install => {
            let executable = executable(context)?;
            let directory = target.parent().ok_or(WRITE_FAILED)?;
            let (created, fresh) = match &record {
                Some(record) => (created(record), Vec::new()),
                None => {
                    let fresh = create_dirs(directory)?;
                    (fresh.clone(), fresh)
                }
            };
            let bytes = render(spec, scope, workspace, executable, &created);
            publish(spec, &target, bytes.as_bytes(), record.is_some()).inspect_err(|_| {
                remove_created(&fresh);
            })
        }
    }
}

fn created(record: &Value) -> Vec<String> {
    record["created"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|dir| dir.as_str().map(str::to_owned))
        .collect()
}

/// Create the missing directories down to `directory`; the created ones,
/// outermost first.
fn create_dirs(directory: &Path) -> Result<Vec<String>, &'static str> {
    let mut missing = Vec::new();
    let mut current = Some(directory);
    while let Some(dir) = current {
        match fs::symlink_metadata(dir) {
            Ok(metadata) if metadata.is_dir() => break,
            Ok(_) => return Err(WRITE_FAILED),
            Err(error) if error.kind() == io::ErrorKind::NotFound => missing.push(dir),
            Err(_) => return Err(WRITE_FAILED),
        }
        current = dir.parent();
    }
    let mut created = Vec::new();
    for dir in missing.into_iter().rev() {
        if fs::create_dir(dir).is_err() {
            remove_created(&created);
            return Err(WRITE_FAILED);
        }
        created.push(dir.to_string_lossy().into_owned());
    }
    Ok(created)
}

/// Remove the directories an install created, innermost first, while empty.
fn remove_created(created: &[String]) {
    for dir in created.iter().rev() {
        if fs::remove_dir(dir).is_err() {
            break;
        }
    }
}

/// Write `bytes` to a private temporary beside `target`, then publish it:
/// a fresh install links it (never replacing a file that appeared), a
/// reinstall renames it over ARC's own file.
fn publish(
    spec: &ExtensionSpec,
    target: &Path,
    bytes: &[u8],
    replace: bool,
) -> Result<(), &'static str> {
    let random = arc_core::process_identity::random_job_id().map_err(|_| WRITE_FAILED)?;
    let temporary = target.with_file_name(format!(".arc-{}-{random}.tmp", spec.vendor.as_str()));
    let written = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if replace {
            fs::rename(&temporary, target)
        } else {
            fs::hard_link(&temporary, target)
        }
    })();
    let _ = fs::remove_file(&temporary);
    match written {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(NOT_OURS),
        Err(_) => Err(WRITE_FAILED),
    }
}

/// The managed answer to one shell tool event, or `None` to pass it
/// through unchanged.
pub(crate) fn handle(spec: &ExtensionSpec, event: &Value, context: &HookContext) -> Option<Value> {
    let flag = |name: &str| std::env::var_os(name).as_deref() == Some("1".as_ref());
    if flag("ARC_HOOKS_DISABLED")
        || flag(spec.disabled)
        || std::env::var_os("SSH_CONNECTION").is_some()
        || event.get("hook_event_name")?.as_str()? != spec.event
        || event.get("tool_name")?.as_str()? != spec.tool
        || !Path::new(event.get("cwd")?.as_str()?).is_absolute()
    {
        return None;
    }
    let command = event.get("tool_input")?.get("command")?.as_str()?;
    let rewritten = rewrite_literal(command, context, Some(&VerifiedSurface))?;
    let rewritten = event_key::keyed(spec.vendor.as_str(), event, command, rewritten);
    Some(json!({ "command": rewritten }))
}

/// The bytes the generated file reads: `{"command": <managed command>}`.
pub(crate) fn wire_response(response: &Value) -> Option<Vec<u8>> {
    let command = response.get("command")?.as_str()?;
    serde_json::to_vec(&json!({ "command": command })).ok()
}

/// The event the generated file sends for one shell tool call.
pub(crate) fn probe_event(spec: &ExtensionSpec, cwd: &Path, session: &str, tool: &str) -> Value {
    json!({
        "hook_event_name": spec.event,
        "tool_name": spec.tool,
        "session_id": session,
        "tool_use_id": tool,
        "cwd": cwd.to_string_lossy(),
        "tool_input": {"command": super::super::super::super::registry::hook_scan::PROBE_COMMAND},
    })
}

/// The modules a vendor loads from `directory`, in name order: `.ts` and
/// `.js` files and one-level package directories.
fn modules(directory: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            !name.is_some_and(|n| n.starts_with('.'))
                && (path.is_dir()
                    || path
                        .extension()
                        .is_some_and(|ext| ext == "ts" || ext == "js"))
        })
        .collect();
    found.sort();
    found
}

/// Whether the module at `path` registers the vendor's shell hook.
fn hooks_event(path: &Path, event: &str) -> bool {
    let sources = if path.is_dir() {
        vec![path.join("index.ts"), path.join("index.js")]
    } else {
        vec![path.to_path_buf()]
    };
    sources.iter().any(|source| {
        fs::read(source).is_ok_and(|bytes| {
            bytes.windows(event.len() + 2).any(|w| {
                matches!(w[0], b'"' | b'\'' | b'`')
                    && w[0] == w[event.len() + 1]
                    && w[1..=event.len()] == *event.as_bytes()
            })
        })
    })
}

/// ARC's file read for `plugins health` and the override scan. A module
/// loaded after ARC's (name order) that registers the same hook may change
/// the command again; its position is reported, never its content.
pub(crate) fn scan(spec: &ExtensionSpec, file: &Path) -> HookScan {
    let bytes = match read(file) {
        Ok(None) => return HookScan::NotInstalled,
        Ok(Some(bytes)) => bytes,
        Err(_) => return HookScan::Unreadable,
    };
    let Some(record) = marker(spec, &bytes) else {
        return HookScan::NotInstalled;
    };
    let command = record["command"].as_str().unwrap_or_default().to_owned();
    let all = file.parent().map(modules).unwrap_or_default();
    let index = all.iter().position(|m| m == file).unwrap_or(0);
    let position = |i: usize| u32::try_from(i + 1).unwrap_or(u32::MAX);
    HookScan::Installed {
        position: position(index),
        command,
        overriding: all
            .iter()
            .enumerate()
            .skip(index + 1)
            .filter(|(_, module)| hooks_event(module, spec.event))
            .map(|(i, _)| position(i))
            .collect(),
        guard: false,
    }
}

#[cfg(test)]
#[path = "extension/tests.rs"]
mod tests;
