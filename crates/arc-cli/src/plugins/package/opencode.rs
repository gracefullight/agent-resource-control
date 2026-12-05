//! Lane B (VND-003): the OpenCode plugin package (SRS §5.3 L373), an npm
//! plugin whose server part wraps the existing generated OpenCode plugin
//! ([`super::pi::js_package`]). Official documentation checked (retrieved
//! 2026-11-28):
//!
//! - opencode.ai/v2/docs/build/plugins, "package.json": "A published plugin
//!   is an npm package" with `name`, `version`, `type: "module"` and
//!   `exports`, where the server part is `.` (or `./server`) and "The
//!   plugin's `id` comes from its server part's `Plugin.define`"; "Load":
//!   "Plugins under `.opencode/plugins/` load automatically" and "A local
//!   plugin directory with a `package.json` `name` and `exports` loads its
//!   parts through them".
//! - opencode.ai/docs/plugins: OpenCode "loads direct `.ts` and `.js` files
//!   and immediate plugin package directories" from each discovered
//!   `.opencode/plugins/` directory, and "Global plugins use the same layout
//!   under `~/.config/opencode/plugins/`". No `opencode.json(c)` `plugins`
//!   entry is needed for those directories.
//!
//! So the package installs as the directory `arc-opencode-package/` in the
//! documented plugin directory of its scope and registers nothing in a
//! config file. Its manifest holds the documented `name`, `version`, `type`
//! and `exports` (server part only) and the documented optional npm
//! metadata `description`, `keywords` and `license`. The generated module
//! imports `@opencode/plugin` only when the host provides it, so the
//! package declares no dependency. The install refuses while
//! `arcctl hooks install opencode` has its ARC file in the same scope.
use super::{
    install_core::{self, PackageNotice},
    pi::js_package,
    registry::{PackageError, PackageFile, PackageFormat},
};
use crate::hooks::{registry::vendors::opencode::SPEC, Scope};
use arc_ipc::plugins::VendorId;
use serde_json::json;
use std::path::{Path, PathBuf};

pub(super) struct Format;

/// The package directory and npm name.
pub(crate) const NAME: &str = "arc-opencode-package";
const MODULE: &str = "index.ts";
/// Every package.json key ARC writes (documented by OpenCode or npm).
pub(crate) const MANIFEST_KEYS: [&str; 7] = [
    "name",
    "version",
    "description",
    "keywords",
    "license",
    "type",
    "exports",
];

const DESCRIPTION: &str = "ARC queues the builds and tests that OpenCode's shell starts while other \
agents build on the same Mac, and meters their CPU and memory. Each recognised build or test \
command is rewritten to run through the local `arcctl` on PATH; every other command passes unchanged.";

fn exports() -> serde_json::Value {
    json!({ ".": format!("./{MODULE}") })
}

fn manifest() -> serde_json::Value {
    let mut manifest = serde_json::Map::new();
    manifest.insert("name".into(), json!(NAME));
    manifest.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
    js_package::metadata(
        &mut manifest,
        DESCRIPTION,
        &["opencode", "opencode-plugin", "arc", "builds", "macos"],
    );
    manifest.insert("type".into(), json!("module"));
    manifest.insert("exports".into(), exports());
    serde_json::Value::Object(manifest)
}

impl PackageFormat for Format {
    fn vendor(&self) -> VendorId {
        VendorId::Opencode
    }

    fn files(&self) -> Result<Vec<PackageFile>, PackageError> {
        Ok(vec![
            (
                MODULE.to_owned(),
                js_package::module("OpenCode", "opencode", NAME, SPEC.body),
            ),
            (
                "package.json".to_owned(),
                js_package::json_file(&manifest()),
            ),
        ])
    }

    fn validate(&self, files: &[PackageFile]) -> Result<(), PackageError> {
        let (manifest, modules) =
            js_package::check("OpenCode", files, &["package.json", MODULE], &MANIFEST_KEYS)?;
        js_package::require("OpenCode", &manifest, "name", &json!(NAME))?;
        js_package::require("OpenCode", &manifest, "type", &json!("module"))?;
        js_package::require("OpenCode", &manifest, "exports", &exports())?;
        modules
            .iter()
            .try_for_each(|(path, bytes)| js_package::owned_module("OpenCode", path, bytes))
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
            command: Some(
                "arcctl hooks run opencode (the arcctl on PATH; a missing one fails open)".into(),
            ),
            see: "each shell command OpenCode sends through its create.before shell hook: the command and its working directory.",
            change: "event.command of a recognised build or test command, rewritten to run through arcctl hook-exec under the local ARC daemon; the working directory, timeout, shell, environment and every other command pass unchanged.",
        })
    }

    fn preflight(&self, scope: Scope, workspace: Option<&Path>) -> Result<(), PackageError> {
        install_core::hook_conflict(VendorId::Opencode, scope, workspace)
    }

    fn is_earlier_package(&self, out: &Path) -> bool {
        js_package::is_earlier(out, NAME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_validates_and_foreign_shapes_are_refused() {
        let files = Format.files().unwrap();
        assert_eq!(files, Format.files().unwrap());
        Format.validate(&files).unwrap();
        let module = String::from_utf8(files[0].1.clone()).unwrap();
        assert!(module.contains(SPEC.body), "wraps the hook plugin");
        for (key, value) in [
            ("exports", json!({"./tui": "./index.ts"})),
            ("dependencies", json!({"@opencode/plugin": "latest"})),
        ] {
            let mut value_json = manifest();
            value_json[key] = value;
            let mut changed = files.clone();
            changed[1].1 = js_package::json_file(&value_json);
            assert!(Format.validate(&changed).is_err(), "{key}");
        }
    }
}
