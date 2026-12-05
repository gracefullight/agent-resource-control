//! The npm-shaped package helpers shared by the Pi and OpenCode formats.
//!
//! Each package wraps the existing generated hook extension instead of a
//! second generator: the same shared runtime
//! (`agent_hooks/vendors/extension/runtime.js`) and the same vendor module
//! (`SPEC.body` of `agent_hooks/vendors/{pi,opencode}.rs`), under an
//! ARC-owned package header. The only differences from the hook file are
//! the header (it names the package Undo) and `ARC_ARCCTL`, which is the
//! bare `arcctl` the runtime resolves from PATH, so the bytes hold no host
//! path and the package is deterministic. A missing arcctl fails open with
//! the runtime's one stderr line.
use super::super::registry::{PackageError, PackageFile};
use crate::hooks::Scope;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const RUNTIME: &str = include_str!("../../../agent_hooks/vendors/extension/runtime.js");

/// The first line of every ARC package module; a module without it is not
/// ARC's.
pub(crate) const OWNED: &str = "// ARC-owned ";

/// The package's generated module: header, constants, runtime, body.
pub(crate) fn module(display: &str, vendor: &str, plugin_id: &str, body: &str) -> Vec<u8> {
    format!(
        "{OWNED}{display} package module, written by `arcctl plugins package {vendor}`. Do not edit; ARC replaces or removes this package.\n\
         // Undo: arcctl plugins uninstall {vendor} --scope user (or --scope workspace --workspace <project>)\n\
         const ARC_ARCCTL = \"arcctl\";\n\
         const ARC_VENDOR = {vendor_json};\n\
         const ARC_PLUGIN_ID = {plugin_json};\n\
         {RUNTIME}\n{body}",
        vendor_json = json!(vendor),
        plugin_json = json!(plugin_id),
    )
    .into_bytes()
}

/// Pretty JSON with a trailing newline.
pub(crate) fn json_file(value: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(value).expect("static manifest");
    bytes.push(b'\n');
    bytes
}

/// The documented optional npm metadata ARC writes in every package.json
/// (docs.npmjs.com/cli/configuring-npm/package-json).
pub(crate) fn metadata(manifest: &mut Map<String, Value>, description: &str, keywords: &[&str]) {
    manifest.insert("description".into(), json!(description));
    manifest.insert("keywords".into(), json!(keywords));
    manifest.insert("license".into(), json!("Apache-2.0"));
}

fn refused(vendor: &str, reason: impl std::fmt::Display) -> PackageError {
    PackageError::Refused(format!(
        "PLUGINS_PACKAGE_INVALID\nThis is not ARC's {vendor} package: {reason}. Nothing was written."
    ))
}

/// The checked package.json object and the package's remaining files.
pub(crate) type Checked<'a> = (Map<String, Value>, Vec<(&'a str, &'a [u8])>);

/// The package.json object of `files`, whose paths must be exactly
/// `expected`, and whose keys must all be in `allowed`.
pub(crate) fn check<'a>(
    vendor: &str,
    files: &'a [PackageFile],
    expected: &[&str],
    allowed: &[&str],
) -> Result<Checked<'a>, PackageError> {
    let mut paths: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
    paths.sort_unstable();
    let mut wanted = expected.to_vec();
    wanted.sort_unstable();
    if paths != wanted {
        return Err(refused(
            vendor,
            format!("it holds {paths:?}, not exactly {wanted:?}"),
        ));
    }
    let bytes = files
        .iter()
        .find(|(path, _)| path == "package.json")
        .map(|(_, bytes)| bytes.as_slice())
        .ok_or_else(|| refused(vendor, "package.json is missing"))?;
    let Ok(Value::Object(manifest)) = serde_json::from_slice::<Value>(bytes) else {
        return Err(refused(vendor, "package.json is not a JSON object"));
    };
    if let Some(key) = manifest.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(refused(
            vendor,
            format!("package.json key '{key}' is not one ARC writes"),
        ));
    }
    let rest = files
        .iter()
        .filter(|(path, _)| path != "package.json")
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    Ok((manifest, rest))
}

/// `value` must equal `expected`.
pub(crate) fn require(
    vendor: &str,
    manifest: &Map<String, Value>,
    key: &str,
    expected: &Value,
) -> Result<(), PackageError> {
    if manifest.get(key) == Some(expected) {
        Ok(())
    } else {
        Err(refused(
            vendor,
            format!("package.json '{key}' is not {expected}"),
        ))
    }
}

/// A module must carry ARC's package header.
pub(crate) fn owned_module(vendor: &str, path: &str, bytes: &[u8]) -> Result<(), PackageError> {
    if bytes.starts_with(OWNED.as_bytes()) && std::str::from_utf8(bytes).is_ok() {
        Ok(())
    } else {
        Err(refused(vendor, format!("{path} is not an ARC module")))
    }
}

/// The documented directory `dir` of `scope`, joined with the package
/// directory `name`.
pub(crate) fn root(
    scope: Scope,
    workspace: Option<&Path>,
    user_dir: &str,
    workspace_dir: &str,
    name: &str,
) -> Result<PathBuf, PackageError> {
    Ok(match scope {
        Scope::User => std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .ok_or_else(|| {
                PackageError::Refused(
                    "HOME must be an absolute directory for a user-scope package. Nothing was written."
                        .into(),
                )
            })?
            .join(user_dir),
        Scope::Workspace => workspace
            .ok_or_else(|| {
                PackageError::Refused(
                    "A workspace scope requires an existing absolute --workspace directory.".into(),
                )
            })?
            .join(workspace_dir),
    }
    .join(name))
}

/// `out/package.json` is a regular file naming the package `name`.
pub(crate) fn is_earlier(out: &Path, name: &str) -> bool {
    let path = out.join("package.json");
    std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file())
        && std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|value| value["name"] == name)
}
