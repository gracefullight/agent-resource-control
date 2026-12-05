//! Lane A's shared pieces for its three package formats (Claude Code,
//! Qwen Code and Antigravity): the package texts, the JSON encoding, the
//! layout and key-set checks, the scope paths and the double-install
//! preflight.
use super::super::{
    install_core,
    registry::{PackageError, PackageFile},
};
use crate::hooks::Scope;
use arc_ipc::plugins::VendorId;
use serde_json::{Map, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// The package name in every Lane A format: lowercase kebab-case, and none
/// of the vendor-reserved words.
pub(crate) const NAME: &str = "arc";
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const AUTHOR: &str = "ARC";
pub(crate) const KEYWORDS: [&str; 5] = ["builds", "macos", "agents", "governor", "metering"];

/// The documented summary of a package whose hook routes builds.
pub(crate) const HOOK_DESCRIPTION: &str = "ARC queues the builds and tests that several AI agents \
start at once on your Mac, so they do not overload it, and meters their CPU and memory use per \
agent. Its PreToolUse hook runs arcctl hooks run for each shell tool call.";

/// The instructions of a package that has no hook: how to run heavy
/// commands through ARC by hand.
pub(crate) const INSTRUCTIONS: &str = "\
# Run heavy local commands through ARC

ARC is a local governor for the Mac. When several agents build at once it
queues them, so the machine stays responsive, and it records each command's
CPU and memory use.

When `arcctl` is on PATH, run each local build, test, lint, type check, dev
server or watch command through it, with the original arguments unchanged:

    arcctl exec -- <original command and arguments>

For example, `cargo build` becomes `arcctl exec -- cargo build`. ARC may
hold the command until a build slot is free; it then runs it once, with the
same working directory, environment and output, and returns its exit status.

Leave these commands unchanged:

- a command that already starts with `arcctl`;
- a command that runs on another machine, such as `ssh` or a remote shell;
- short read-only commands such as `ls`, `cat`, `git status` or `rg`.

If `arcctl` is not installed, run the command as usual.

This file only gives instructions. It installs no hooks and changes no
settings.
";

/// The hook command a package registers: `arcctl` resolved on the PATH
/// the vendor gives its hooks, so the bytes hold no host path. A missing
/// arcctl fails open as the vendor documents a failed hook.
pub(crate) fn hook_command(vendor: VendorId) -> String {
    format!("arcctl hooks run {}", vendor.as_str())
}

/// Two-space JSON with a trailing newline.
pub(crate) fn json_file(value: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(value).expect("a JSON value encodes");
    bytes.push(b'\n');
    bytes
}

fn refused(vendor: VendorId, detail: &str) -> PackageError {
    PackageError::Refused(format!(
        "PLUGINS_PACKAGE_INVALID\nThis is not ARC's {} package: {detail} Nothing was written.",
        vendor.display_name()
    ))
}

/// `files` holds exactly the `expected` paths.
pub(crate) fn expect_paths(
    vendor: VendorId,
    files: &[PackageFile],
    expected: &[&str],
) -> Result<(), PackageError> {
    let found: BTreeSet<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
    let wanted: BTreeSet<&str> = expected.iter().copied().collect();
    if found.len() != files.len() || found != wanted {
        let list = |set: &BTreeSet<&str>| set.iter().copied().collect::<Vec<_>>().join(", ");
        return Err(refused(
            vendor,
            &format!(
                "it holds {}, and the format has exactly {}.",
                list(&found),
                list(&wanted)
            ),
        ));
    }
    Ok(())
}

/// The bytes of `path` in `files`.
pub(crate) fn file<'a>(files: &'a [PackageFile], path: &str) -> Option<&'a [u8]> {
    files
        .iter()
        .find(|(name, _)| name == path)
        .map(|(_, bytes)| bytes.as_slice())
}

/// `path` parsed as a JSON object whose keys are all in `allowed`.
pub(crate) fn object(
    vendor: VendorId,
    files: &[PackageFile],
    path: &str,
    allowed: &[&str],
) -> Result<Map<String, Value>, PackageError> {
    let bytes = file(files, path).ok_or_else(|| refused(vendor, &format!("{path} is missing.")))?;
    let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(bytes) else {
        return Err(refused(vendor, &format!("{path} is not a JSON object.")));
    };
    if let Some(key) = map.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(refused(
            vendor,
            &format!("{path} has the key {key}, which ARC's package does not use."),
        ));
    }
    Ok(map)
}

/// `map[key]` equals `expected`.
pub(crate) fn expect(
    vendor: VendorId,
    path: &str,
    map: &Map<String, Value>,
    key: &str,
    expected: &Value,
) -> Result<(), PackageError> {
    if map.get(key) == Some(expected) {
        return Ok(());
    }
    Err(refused(
        vendor,
        &format!("{path} must set {key} to {expected}."),
    ))
}

/// `path` parses as JSON equal to `expected` (ARC's hook, unchanged).
pub(crate) fn expect_json(
    vendor: VendorId,
    files: &[PackageFile],
    path: &str,
    expected: &Value,
) -> Result<(), PackageError> {
    let parsed = file(files, path).and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok());
    if parsed.as_ref() == Some(expected) {
        return Ok(());
    }
    Err(refused(
        vendor,
        &format!("{path} must hold ARC's hook command unchanged."),
    ))
}

/// The user's HOME, which must be set and absolute.
pub(crate) fn home() -> Result<PathBuf, PackageError> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            PackageError::Refused(
                "An absolute HOME is required for the user scope. Set HOME, then retry. Nothing was written."
                    .into(),
            )
        })
}

/// `user` below HOME or `project` below the workspace.
pub(crate) fn scoped(
    scope: Scope,
    workspace: Option<&Path>,
    user: &str,
    project: &str,
) -> Result<PathBuf, PackageError> {
    match (scope, workspace) {
        (Scope::User, _) => Ok(home()?.join(user)),
        (Scope::Workspace, Some(dir)) => Ok(dir.join(project)),
        (Scope::Workspace, None) => Err(PackageError::Refused(
            "A workspace scope requires an existing absolute --workspace directory.".into(),
        )),
    }
}

/// Refuse a package while ARC's hook entry for the vendor already handles
/// the same tool calls: the same scope, and for a workspace package also
/// the user scope, whose hooks run in every workspace.
pub(crate) fn preflight(
    vendor: VendorId,
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<(), PackageError> {
    install_core::hook_conflict(vendor, scope, workspace)?;
    if matches!(scope, Scope::Workspace) {
        install_core::hook_conflict(vendor, Scope::User, None)?;
    }
    Ok(())
}

/// `--out` holds an earlier package: a regular JSON file at `manifest`
/// whose `pointer` names ARC's package.
pub(crate) fn is_earlier(out: &Path, manifest: &str, pointer: &str) -> bool {
    let path = out.join(manifest);
    fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file())
        && fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|value| value.pointer(pointer) == Some(&Value::from(NAME)))
}
