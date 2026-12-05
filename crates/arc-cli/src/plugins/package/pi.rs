//! Lane B (VND-003): the Pi package (SRS §5.3 L371, SRC-PI-PKG), an npm
//! `pi-package` that wraps the existing generated Pi extension
//! ([`js_package`]). Official documentation checked (retrieved 2026-11-28):
//!
//! - docs.pi.dev/latest/packages, "Package requirements": add `"pi-package"`
//!   to `keywords` ("makes an npm package eligible for discovery in the Pi
//!   package gallery") and declare resource paths under `pi`
//!   (`extensions`, `skills`, `prompts`, `themes`; optional `image`,
//!   `video`, `changelogPath`), relative to the package root. Host-provided
//!   packages go in `peerDependencies`; this package imports none, so it
//!   declares no dependencies.
//! - docs.pi.dev/latest/extensions, auto-discovery (no `settings.json`
//!   entry needed): `~/.pi/agent/extensions/*/package.json` with a
//!   `pi.extensions` field, and the same layout under the project-local
//!   `.pi/extensions/` (loaded only after the project is trusted);
//!   discovery stops at one directory level.
//!
//! So the package installs as the directory `arc-pi-package/` in the
//! documented extension directory of its scope, and registers nothing in a
//! settings file. Its manifest holds the documented `name`, `version`,
//! `keywords`, `pi` and the documented optional npm metadata
//! `description` and `license`; nothing else. The install refuses while
//! `arcctl hooks install pi` has its ARC file in the same scope
//! (`install_core::hook_conflict`), so one tool call is managed once.
#[path = "pi/js_package.rs"]
pub(super) mod js_package;

use super::{
    install_core::{self, PackageNotice},
    registry::{PackageError, PackageFile, PackageFormat},
};
use crate::hooks::{registry::vendors::pi::SPEC, Scope};
use arc_ipc::plugins::VendorId;
use serde_json::json;
use std::path::{Path, PathBuf};

pub(super) struct Format;

/// The package directory and npm name.
pub(crate) const NAME: &str = "arc-pi-package";
/// The module path the manifest declares.
const MODULE: &str = "extensions/arc-pi.ts";
/// Every package.json key ARC writes (documented by Pi or npm).
pub(crate) const MANIFEST_KEYS: [&str; 6] = [
    "name",
    "version",
    "description",
    "keywords",
    "license",
    "pi",
];

const DESCRIPTION: &str = "ARC queues the builds and tests that Pi's bash tool starts while other \
agents build on the same Mac, and meters their CPU and memory. Each recognised build or test \
command is rewritten to run through the local `arcctl` on PATH; every other call passes unchanged.";

fn manifest() -> serde_json::Value {
    let mut manifest = serde_json::Map::new();
    manifest.insert("name".into(), json!(NAME));
    manifest.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
    js_package::metadata(
        &mut manifest,
        DESCRIPTION,
        &["pi-package", "arc", "builds", "macos", "governor"],
    );
    manifest.insert(
        "pi".into(),
        json!({ "extensions": [format!("./{MODULE}")] }),
    );
    serde_json::Value::Object(manifest)
}

impl PackageFormat for Format {
    fn vendor(&self) -> VendorId {
        VendorId::Pi
    }

    fn files(&self) -> Result<Vec<PackageFile>, PackageError> {
        Ok(vec![
            (
                MODULE.to_owned(),
                js_package::module("Pi", "pi", NAME, SPEC.body),
            ),
            (
                "package.json".to_owned(),
                js_package::json_file(&manifest()),
            ),
        ])
    }

    fn validate(&self, files: &[PackageFile]) -> Result<(), PackageError> {
        let (manifest, modules) =
            js_package::check("Pi", files, &["package.json", MODULE], &MANIFEST_KEYS)?;
        js_package::require("Pi", &manifest, "name", &json!(NAME))?;
        js_package::require(
            "Pi",
            &manifest,
            "pi",
            &json!({ "extensions": [format!("./{MODULE}")] }),
        )?;
        if !manifest["keywords"]
            .as_array()
            .is_some_and(|keywords| keywords.contains(&json!("pi-package")))
        {
            return Err(PackageError::Refused(
                "PLUGINS_PACKAGE_INVALID\nThis is not ARC's Pi package: keywords lack \"pi-package\". Nothing was written."
                    .into(),
            ));
        }
        modules
            .iter()
            .try_for_each(|(path, bytes)| js_package::owned_module("Pi", path, bytes))
    }

    fn install_root(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, PackageError> {
        js_package::root(scope, workspace, SPEC.user_dir, SPEC.workspace_dir, NAME)
    }

    fn notice(&self) -> Result<PackageNotice, PackageError> {
        Ok(PackageNotice {
            command: Some("arcctl hooks run pi (the arcctl on PATH; a missing one fails open)".into()),
            see: "the tool_call event Pi sends for each bash tool call: the session id, the tool call id, the working directory and the command.",
            change: "event.input.command of a recognised build or test bash call, rewritten to run through arcctl hook-exec under the local ARC daemon; every other tool call and input field passes unchanged. A project-scope package loads only once Pi trusts the project.",
        })
    }

    fn preflight(&self, scope: Scope, workspace: Option<&Path>) -> Result<(), PackageError> {
        install_core::hook_conflict(VendorId::Pi, scope, workspace)
    }

    fn is_earlier_package(&self, out: &Path) -> bool {
        js_package::is_earlier(out, NAME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The generated package passes its own validation, is byte-stable and
    /// wraps the hook extension's vendor module; a foreign key, a missing
    /// keyword or an extra file is refused.
    #[test]
    fn the_package_validates_and_foreign_shapes_are_refused() {
        let files = Format.files().unwrap();
        assert_eq!(files, Format.files().unwrap());
        Format.validate(&files).unwrap();
        let module = String::from_utf8(files[0].1.clone()).unwrap();
        assert!(module.contains(SPEC.body) && module.contains("const ARC_ARCCTL = \"arcctl\";"));
        let mut extra = files.clone();
        extra.push(("index.ts".into(), b"x".to_vec()));
        assert!(Format.validate(&extra).is_err());
        for (key, value) in [("main", json!("x.js")), ("keywords", json!(["arc"]))] {
            let mut value_json = manifest();
            value_json[key] = value;
            let mut changed = files.clone();
            changed[1].1 = js_package::json_file(&value_json);
            assert!(Format.validate(&changed).is_err(), "{key}");
        }
        let mut foreign = files;
        foreign[0].1 = b"export default () => {}".to_vec();
        assert!(Format.validate(&foreign).is_err());
    }
}
