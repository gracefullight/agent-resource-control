//! Lane C (VND-003, VND-016): install the unchanged Codex public package
//! ([`super::codex`]) into a Codex profile, the documented local plugin
//! location, so `arcctl plugins update codex` has an installed package to
//! verify against. Lane C owns this module in wave 2 (contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`). The package holds no
//! local hooks (AT-PLG-02); `arcctl hooks install codex` stays separate.
//!
//! Source, retrieved 2026-11-28 with a direct page fetch:
//! https://developers.openai.com/codex/plugins/build, "Install a local
//! plugin" and "Marketplace files":
//! - personal plugins are stored under `~/.codex/plugins/`, listed by the
//!   personal marketplace `~/.agents/plugins/marketplace.json`; repo
//!   plugins are stored under `$REPO_ROOT/plugins/`, listed by
//!   `$REPO_ROOT/.agents/plugins/marketplace.json`;
//! - each plugin entry has `name`, `source.source` (`local`) and
//!   `source.path`, relative to the marketplace root, starting with `./`
//!   and inside that root ("Codex resolves `source.path` relative to the
//!   marketplace root, not relative to the `.agents/plugins/` folder"), and
//!   always `policy.installation`, `policy.authentication` and `category`;
//! - a local plugin is updated by updating the directory its marketplace
//!   entry points to, which is what `arcctl plugins update codex` replaces.
//!
//! The marketplace root is HOME (user scope) or the workspace. A missing
//! marketplace file is created with ARC's entry and removed again on
//! uninstall only while it still holds exactly those bytes; an existing one
//! gains only ARC's entry, spliced in byte for byte ([`marketplace`]), and
//! uninstall restores its previous bytes.
use super::{
    install_core::{PackageNotice, SettingsEdit},
    registry::{PackageError, PackageFile},
};
use crate::hooks::Scope;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[path = "codex_install/marketplace.rs"]
mod marketplace;
#[path = "codex_install/validate.rs"]
mod validate;

/// The plugin name in the package manifest and the marketplace entry.
pub(super) const PLUGIN: &str = "arc";
const MARKETPLACE: &str = ".agents/plugins/marketplace.json";

/// The documented manifest keys and layout of an installed or reviewed
/// Codex package: the hook-free ARC package only.
pub(super) fn validate(files: &[PackageFile]) -> Result<(), PackageError> {
    validate::package(files).map_err(|error| {
        PackageError::Refused(format!(
            "PLUGINS_PACKAGE_INVALID\nThe Codex package does not match the documented hook-free ARC layout: {error}. Nothing was written."
        ))
    })
}

fn home() -> Result<PathBuf, PackageError> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .ok_or_else(|| {
            PackageError::Refused(
                "HOME is not an absolute directory; set HOME to your home directory and retry. Nothing was written."
                    .into(),
            )
        })
}

/// The marketplace root of `scope`: HOME, or the workspace.
fn base(scope: Scope, workspace: Option<&Path>) -> Result<PathBuf, PackageError> {
    match (scope, workspace) {
        (Scope::User, _) => home(),
        (Scope::Workspace, Some(dir)) => Ok(dir.to_path_buf()),
        (Scope::Workspace, None) => Err(PackageError::Refused(
            "A workspace scope requires an existing absolute --workspace directory.".into(),
        )),
    }
}

/// The documented local plugin directory for `scope`.
pub(super) fn install_root(
    scope: Scope,
    workspace: Option<&Path>,
) -> Result<PathBuf, PackageError> {
    let base = base(scope, workspace)?;
    Ok(match scope {
        Scope::User => base.join(".codex/plugins").join(PLUGIN),
        Scope::Workspace => base.join("plugins").join(PLUGIN),
    })
}

/// ARC's marketplace entry for a package at `path` (`./...`).
fn entry(path: &str) -> Value {
    json!({
        "name": PLUGIN,
        "source": { "source": "local", "path": path },
        "policy": { "installation": "AVAILABLE", "authentication": "ON_INSTALL" },
        "category": "Productivity",
    })
}

/// The marketplace file ARC creates when none exists.
fn created(scope: Scope, path: &str) -> Value {
    let name = match scope {
        Scope::User => "local-personal",
        Scope::Workspace => "local-repo",
    };
    json!({ "name": name, "plugins": [entry(path)] })
}

fn encode(value: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(value).expect("JSON value");
    bytes.push(b'\n');
    bytes
}

/// Add ARC's entry to the marketplace bytes (None: absent).
pub(super) fn add_entry(
    scope: Scope,
    shown: &str,
    path: &str,
    current: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    match current {
        None => Ok(encode(&created(scope, path))),
        Some(bytes) => marketplace::add(bytes, &entry(path), PLUGIN, shown),
    }
}

/// Remove ARC's entry from the installed marketplace bytes; `None` removes
/// a file that still holds exactly the bytes ARC created.
pub(super) fn remove_entry(
    scope: Scope,
    shown: &str,
    path: &str,
    current: &[u8],
) -> Result<Option<Vec<u8>>, String> {
    if current == encode(&created(scope, path)) {
        return Ok(None);
    }
    marketplace::remove(current, &entry(path), shown).map(Some)
}

/// The documented marketplace registration of the package at `root`.
pub(super) fn settings(
    scope: Scope,
    workspace: Option<&Path>,
    root: &Path,
) -> Result<Vec<SettingsEdit>, PackageError> {
    let base = base(scope, workspace)?;
    let relative = root
        .strip_prefix(&base)
        .ok()
        .and_then(Path::to_str)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| {
            PackageError::Refused(format!(
                "The Codex plugin directory {} is not inside the marketplace root {}. Nothing was written.",
                root.display(),
                base.display()
            ))
        })?;
    let source = format!("./{relative}");
    let path = base.join(MARKETPLACE);
    let shown = path.display().to_string();
    let (install_shown, install_source) = (shown.clone(), source.clone());
    Ok(vec![SettingsEdit {
        path,
        role: "Codex marketplace entry",
        install: Box::new(move |current| {
            add_entry(scope, &install_shown, &install_source, current)
        }),
        uninstall: Box::new(move |current| remove_entry(scope, &shown, &source, current)),
    }])
}

pub(super) fn notice() -> Result<PackageNotice, PackageError> {
    Ok(PackageNotice {
        command: None,
        see: "the ARC skill's instructions, which Codex reads when it plans a build or test; \
the package has no hooks and sees no tool call",
        change:
            "nothing by itself: the skill asks Codex to run heavy commands through arcctl exec. \
Local hooks stay the separate arcctl hooks install codex",
    })
}

/// A refusal before the notice: none, because the package has no hooks and
/// so cannot handle a tool call twice alongside `arcctl hooks install codex`.
pub(super) fn preflight(_scope: Scope, _workspace: Option<&Path>) -> Result<(), PackageError> {
    Ok(())
}

#[cfg(test)]
#[path = "codex_install/tests.rs"]
mod tests;
