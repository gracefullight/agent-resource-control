//! Lane B (VND-003): the DeepSeek Harness Cordis bundle (SRS §5.3 L370,
//! SRC-DEEPSEEK), an npm package declaring `dsh.bundle` that wraps the
//! existing generated Guard plugin (`agent_hooks/vendors/deepseek_harness/
//! plugin.mjs`); there is no second generator. Official documentation
//! checked (github.com/deepseek-ai/deepseek-harness, branch master,
//! retrieved 2026-11-28):
//!
//! - `docs/user/develop/basic/publish.md`, "The bundle manifest": a bundle
//!   is an npm package shipping a configuration layer; its `package.json`
//!   declares `dsh.bundle.patch` (one patch file or an ordered list,
//!   relative to the package root), beside `name`, `version`, `type`,
//!   `main` and `files`. The patch is a YAML array whose plugin rows
//!   reference the package by name, "so Node resolution finds the installed
//!   code". A profile is a directory under `$DSH_HOME/profiles/<name>`
//!   whose `package.json` declares the ordered `dsh.profile.bundles` list;
//!   `dsh plugin --profile <name> add ./dir` links the checkout and appends
//!   the bundle to that list.
//! - `apps/cli/reference/README.md`, "Profile boot": the effective tree
//!   applies each bundle patch named in `dsh.profile.bundles` in list
//!   order, then the profile's own `cordis.patch.yml`, then the home-level
//!   `$DSH_HOME/cordis.patch.yml`; later layers win per row. "Bundle names
//!   resolve from the dsh installation first, then from the profile
//!   directory... out-of-tree bundles come from the profile's pnpm-managed
//!   `node_modules`." `dsh plugin` "initializes a base-backed profile",
//!   whose first bundle is `@deepseek-ai/dsh-base`.
//! - `packages/util/package-manifest/README.md`: local profile readers use
//!   `Partial<DshPackageManifest>`, "because profiles need no published
//!   version", so a created profile manifest needs no `name`.
//! - `docs/config-catalog.md`: `DSH_HOME` defaults to `~/.dsh`.
//!
//! So the package installs as the directory `arc-dsh-bundle/` in the
//! documented resolution location of the dedicated base-backed profile
//! `arc` (`$DSH_HOME/profiles/arc/node_modules/arc-dsh-bundle`), where the
//! loader resolves out-of-tree bundles, and registers the bundle name in
//! that profile's `dsh.profile.bundles`. ARC runs no package manager: it
//! publishes the bundle bytes at the resolution location itself and writes
//! no `dependencies` entry, whose `link:` form would name a target no
//! package manager linked. The user boots the managed composition with
//! `dsh --profile arc`; no file needs a manual edit. A created profile
//! holds only `private` and `dsh.profile.bundles`, and uninstall deletes it
//! only while it holds exactly ARC's bytes. An existing user manifest is
//! edited by a byte-exact splice and restored byte for byte ([`profile`]).
//!
//! The manifest holds the documented `name`, `version`, `type`, `main`,
//! `files` and `dsh` keys and the documented optional npm metadata
//! `description`, `keywords` and `license`; nothing else. No `engines.dsh`
//! or peer range is declared, which imposes no host constraint. The install
//! refuses while `arcctl hooks install deepseek-harness` has its home-layer
//! row (`install_core::hook_conflict`), so one tool call is managed once.
//! DeepSeek Harness documents no project-scope file, so the workspace scope
//! is refused unwritten.
use super::{
    install_core::{self, PackageNotice, SettingsEdit},
    pi::js_package,
    registry::{PackageError, PackageFile, PackageFormat},
};
use crate::hooks::Scope;
use arc_ipc::plugins::VendorId;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

mod profile;

pub(super) struct Format;

/// The package directory and npm name.
pub(crate) const NAME: &str = "arc-dsh-bundle";
/// The plugin module the manifest's `main` and the patch row resolve to.
const MODULE: &str = "index.js";
/// The bundle's configuration layer.
const PATCH: &str = "cordis.patch.yml";
/// Every package.json key ARC writes (documented by DSH or npm).
pub(crate) const MANIFEST_KEYS: [&str; 9] = [
    "name",
    "version",
    "description",
    "keywords",
    "license",
    "type",
    "main",
    "files",
    "dsh",
];
/// The dedicated base-backed profile the bundle registers in.
const PROFILE: &str = "arc";
/// The first bundle of a base-backed profile (publish.md).
const BASE: &str = "@deepseek-ai/dsh-base";

/// The documented bundle patch: one insert row naming the package, so Node
/// resolution finds the installed module (publish.md).
const PATCH_BYTES: &str = "- insert:\n    - id: arc-guard\n      name: arc-dsh-bundle\n";

/// The existing generated plugin, wrapped: the arcctl constant becomes the
/// bare `arcctl` the host resolves from PATH (a missing one fails open),
/// and the header names the package Undo. No other byte changes.
const TEMPLATE: &str = include_str!("../../agent_hooks/vendors/deepseek_harness/plugin.mjs");

const DESCRIPTION: &str = "ARC queues the builds and tests that DeepSeek Harness's bash tool starts \
while other agents build on the same Mac, and meters their CPU and memory. Each recognised build or \
test command is denied with the managed arcctl command to run instead; every other call passes \
through unchanged.";

fn module() -> Vec<u8> {
    TEMPLATE
        .replacen("\"__ARC_ARCCTL__\"", "\"arcctl\"", 1)
        .replacen(
            "Undo: arcctl hooks uninstall deepseek-harness --scope user",
            "Undo: arcctl plugins uninstall deepseek-harness --scope user",
            1,
        )
        .into_bytes()
}

fn manifest() -> Value {
    let mut manifest = Map::new();
    manifest.insert("name".into(), json!(NAME));
    manifest.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
    js_package::metadata(
        &mut manifest,
        DESCRIPTION,
        &[
            "dsh",
            "deepseek-harness",
            "cordis",
            "arc",
            "builds",
            "macos",
        ],
    );
    manifest.insert("type".into(), json!("module"));
    manifest.insert("main".into(), json!(format!("./{MODULE}")));
    manifest.insert("files".into(), json!([MODULE, PATCH]));
    manifest.insert(
        "dsh".into(),
        json!({ "bundle": { "patch": format!("./{PATCH}") } }),
    );
    Value::Object(manifest)
}

/// `$DSH_HOME`, defaulting to `~/.dsh` (docs/config-catalog.md).
fn dsh_home() -> Result<PathBuf, PackageError> {
    if let Some(home) = std::env::var_os("DSH_HOME").filter(|value| !value.is_empty()) {
        let home = PathBuf::from(home);
        return if home.is_absolute() {
            Ok(home)
        } else {
            Err(PackageError::Refused(
                "DSH_HOME must be an absolute directory for the DeepSeek Harness package. Nothing was written."
                    .into(),
            ))
        };
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join(".dsh"))
        .ok_or_else(|| {
            PackageError::Refused(
                "HOME must be an absolute directory for the DeepSeek Harness package. Nothing was written."
                    .into(),
            )
        })
}

fn profile_dir() -> Result<PathBuf, PackageError> {
    Ok(dsh_home()?.join("profiles").join(PROFILE))
}

fn no_workspace() -> PackageError {
    PackageError::Refused(
        "DeepSeek Harness documents no workspace scope for packages; nothing was written.".into(),
    )
}

impl PackageFormat for Format {
    fn vendor(&self) -> VendorId {
        VendorId::DeepseekHarness
    }

    fn files(&self) -> Result<Vec<PackageFile>, PackageError> {
        Ok(vec![
            (
                "package.json".to_owned(),
                js_package::json_file(&manifest()),
            ),
            (PATCH.to_owned(), PATCH_BYTES.as_bytes().to_vec()),
            (MODULE.to_owned(), module()),
        ])
    }

    fn validate(&self, files: &[PackageFile]) -> Result<(), PackageError> {
        let (manifest, rest) = js_package::check(
            "DeepSeek Harness",
            files,
            &["package.json", PATCH, MODULE],
            &MANIFEST_KEYS,
        )?;
        js_package::require("DeepSeek Harness", &manifest, "name", &json!(NAME))?;
        js_package::require("DeepSeek Harness", &manifest, "type", &json!("module"))?;
        js_package::require(
            "DeepSeek Harness",
            &manifest,
            "main",
            &json!(format!("./{MODULE}")),
        )?;
        js_package::require(
            "DeepSeek Harness",
            &manifest,
            "files",
            &json!([MODULE, PATCH]),
        )?;
        js_package::require(
            "DeepSeek Harness",
            &manifest,
            "dsh",
            &json!({ "bundle": { "patch": format!("./{PATCH}") } }),
        )?;
        for (path, bytes) in rest {
            let expected = match path {
                PATCH => PATCH_BYTES.as_bytes(),
                MODULE => &module(),
                _ => unreachable!("check names exactly the package files"),
            };
            if bytes != expected {
                return Err(PackageError::Refused(format!(
                    "PLUGINS_PACKAGE_INVALID\nThis is not ARC's DeepSeek Harness package: {path} is not the generated file. Nothing was written."
                )));
            }
        }
        Ok(())
    }

    fn install_root(
        &self,
        scope: Scope,
        _workspace: Option<&Path>,
    ) -> Result<PathBuf, PackageError> {
        match scope {
            Scope::User => Ok(profile_dir()?.join("node_modules").join(NAME)),
            Scope::Workspace => Err(no_workspace()),
        }
    }

    fn settings(
        &self,
        scope: Scope,
        _workspace: Option<&Path>,
        _root: &Path,
    ) -> Result<Vec<SettingsEdit>, PackageError> {
        if !matches!(scope, Scope::User) {
            return Err(no_workspace());
        }
        let path = profile_dir()?.join("package.json");
        let shown = path.display().to_string();
        Ok(vec![SettingsEdit {
            path,
            role: "DeepSeek Harness profile manifest (dsh.profile.bundles)",
            install: Box::new(move |previous| profile::install(previous, &shown)),
            uninstall: Box::new(profile::uninstall),
        }])
    }

    fn notice(&self) -> Result<PackageNotice, PackageError> {
        Ok(PackageNotice {
            command: Some(
                "the bundle's tools/pre-execute listener asks arcctl hooks run deepseek-harness \
                 (the arcctl on PATH; a missing one fails open)"
                    .into(),
            ),
            see: "each bash tool call DeepSeek Harness sends through its tools/pre-execute waterfall: the call ids, the working directory and the command.",
            change: "a recognised build or test bash call is denied with the managed arcctl hook-exec command to run instead, under the local ARC daemon; every other call passes through next() unchanged. Boot the managed profile with dsh --profile arc.",
        })
    }

    fn preflight(&self, scope: Scope, workspace: Option<&Path>) -> Result<(), PackageError> {
        install_core::hook_conflict(VendorId::DeepseekHarness, scope, workspace)
    }

    fn is_earlier_package(&self, out: &Path) -> bool {
        js_package::is_earlier(out, NAME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The generated bundle passes its own validation, is byte-stable and
    /// wraps the generated Guard plugin; a foreign key, a changed patch or
    /// module, or an extra file is refused.
    #[test]
    fn the_bundle_validates_and_foreign_shapes_are_refused() {
        let files = Format.files().unwrap();
        assert_eq!(files, Format.files().unwrap());
        Format.validate(&files).unwrap();
        let module = String::from_utf8(files[2].1.clone()).unwrap();
        assert!(module.contains("const ARCCTL = \"arcctl\""));
        assert!(module.contains("hooks run deepseek-harness"));
        assert!(module.contains("Undo: arcctl plugins uninstall deepseek-harness --scope user"));
        assert!(!module.contains("__ARC_ARCCTL__"));
        let mut extra = files.clone();
        extra.push(("README.md".into(), b"x".to_vec()));
        assert!(Format.validate(&extra).is_err());
        for (key, value) in [
            ("engines", json!({"dsh": ">=0.2.0"})),
            ("dependencies", json!({"@deepseek-ai/dsh-base": "latest"})),
            ("dsh", json!({"bundle": {"patch": "./other.yml"}})),
        ] {
            let mut value_json = manifest();
            value_json[key] = value;
            let mut changed = files.clone();
            changed[0].1 = js_package::json_file(&value_json);
            assert!(Format.validate(&changed).is_err(), "{key}");
        }
        for index in [1, 2] {
            let mut changed = files.clone();
            changed[index].1 = b"foreign".to_vec();
            assert!(Format.validate(&changed).is_err(), "{index}");
        }
    }

    /// The registered profile edit creates and deletes ARC's own manifest,
    /// and splices into a non-canonical user manifest and back byte for
    /// byte; the cases are in `deepseek_harness/profile_tests.rs`.
    #[test]
    fn the_profile_edit_registers_and_restores_the_bundle_selection() {
        let edit = &Format.settings(Scope::User, None, Path::new("/r")).unwrap()[0];
        let created = (edit.install)(None).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&created).unwrap(),
            json!({ "private": true, "dsh": { "profile": { "bundles": [BASE, NAME] } } })
        );
        assert_eq!((edit.uninstall)(&created).unwrap(), None);
        let before = b"{\"name\":\"dsh-profile-arc\",\t\"dsh\":{\"profile\":{\"bundles\":[\"other-plugin\",\"@deepseek-ai/dsh-base\"]}},\"size\":1.50}".to_vec();
        let installed = (edit.install)(Some(&before)).unwrap();
        let value: Value = serde_json::from_slice(&installed).unwrap();
        assert_eq!(
            value["dsh"]["profile"]["bundles"],
            json!(["other-plugin", BASE, NAME])
        );
        assert_eq!((edit.uninstall)(&installed).unwrap(), Some(before));
        let refused = (edit.install)(Some(&installed)).unwrap_err();
        assert!(
            refused.starts_with("PLUGINS_INSTALL_PRESENT\n"),
            "{refused}"
        );
    }
}
