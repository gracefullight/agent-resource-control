//! Lane A (VND-003): the Qwen Code extension (SRS §5.3 L369, SRC-QWEN-EXT).
//! Lane A owns this module in wave 2 (contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`).
//!
//! Official documentation, read 2026-11-28 (QwenLM/qwen-code, branch main,
//! `docs/users/extension/introduction.md`, published at
//! qwenlm.github.io/qwen-code-docs/en/users/extension/introduction/):
//! - "On startup, Qwen Code looks for extensions in `<home>/.qwen/extensions`.
//!   Native Qwen extensions exist as a directory that contains a
//!   `qwen-extension.json` file", for example
//!   `<home>/.qwen/extensions/my-extension/qwen-extension.json`.
//! - The `qwen-extension.json` keys are `name` ("we expect this name to match
//!   the extension directory name"), `version`, `mcpServers`, `channels`,
//!   `contextFileName`, `commands`, `skills`, `agents`, `workflows` and
//!   `settings`. ARC writes `name`, `version` and `contextFileName`.
//! - `contextFileName`: "The name of the file that contains the context for
//!   the extension. This will be used to load the context from the
//!   extension directory."
//! - "Extensions are, by default, enabled across all workspaces." The
//!   project scope (`--scope project`) is an enablement choice that Qwen
//!   Code records itself; the docs name no workspace extension directory.
//!   So the package installs in user scope only, and a workspace install
//!   is refused without a write.
//!
//! The extension page documents no hook key and no hook file for a native
//! extension (`hooks.md` lists extensions only as a hook source in the run
//! order), so the package carries no hook: its context file tells the
//! model to run builds as `arcctl exec -- <command>`. The automatic route
//! stays `arcctl hooks install qwen-code`, and the install refuses while
//! that hook is installed, so one build is never governed twice.
use super::{
    claude_code::lane_a::{self, NAME, VERSION},
    install_core::PackageNotice,
    registry::{PackageError, PackageFile, PackageFormat},
};
use crate::hooks::Scope;
use arc_ipc::plugins::VendorId;
use serde_json::json;
use std::path::{Path, PathBuf};

const VENDOR: VendorId = VendorId::QwenCode;
pub(crate) const MANIFEST: &str = "qwen-extension.json";
pub(crate) const CONTEXT: &str = "QWEN.md";
/// The extension directory, named after the extension.
const ROOT: &str = ".qwen/extensions/arc";
const KEYS: &[&str] = &["name", "version", "contextFileName"];

pub(super) struct Format;

impl PackageFormat for Format {
    fn vendor(&self) -> VendorId {
        VENDOR
    }

    fn files(&self) -> Result<Vec<PackageFile>, PackageError> {
        let manifest = json!({"name": NAME, "version": VERSION, "contextFileName": CONTEXT});
        Ok(vec![
            (MANIFEST.into(), lane_a::json_file(&manifest)),
            (CONTEXT.into(), lane_a::INSTRUCTIONS.as_bytes().to_vec()),
        ])
    }

    fn validate(&self, files: &[PackageFile]) -> Result<(), PackageError> {
        lane_a::expect_paths(VENDOR, files, &[MANIFEST, CONTEXT])?;
        let manifest = lane_a::object(VENDOR, files, MANIFEST, KEYS)?;
        lane_a::expect(VENDOR, MANIFEST, &manifest, "name", &json!(NAME))?;
        lane_a::expect(
            VENDOR,
            MANIFEST,
            &manifest,
            "contextFileName",
            &json!(CONTEXT),
        )?;
        if std::str::from_utf8(lane_a::file(files, CONTEXT).unwrap_or_default()).is_err() {
            return Err(PackageError::Refused(format!(
                "PLUGINS_PACKAGE_INVALID\n{CONTEXT} is not UTF-8 text. Nothing was written."
            )));
        }
        Ok(())
    }

    fn install_root(
        &self,
        scope: Scope,
        _workspace: Option<&Path>,
    ) -> Result<PathBuf, PackageError> {
        match scope {
            Scope::User => Ok(lane_a::home()?.join(ROOT)),
            Scope::Workspace => Err(PackageError::Refused(
                "PLUGINS_INSTALL_SCOPE_UNSUPPORTED\nQwen Code documents extensions only in ~/.qwen/extensions, so ARC installs its \
Qwen Code extension in user scope: arcctl plugins install qwen-code --scope user. To keep it off in one project, run \
qwen extensions disable arc --scope=workspace there. Nothing was written."
                    .into(),
            )),
        }
    }

    fn notice(&self) -> Result<PackageNotice, PackageError> {
        Ok(PackageNotice {
            command: None,
            see: "nothing: the extension has no hook and no MCP server; Qwen Code reads its QWEN.md as context in each session.",
            change: "nothing by itself: QWEN.md asks the model to run builds and tests as arcctl exec -- <command>, which queues them under the local ARC daemon.",
        })
    }

    fn preflight(&self, scope: Scope, workspace: Option<&Path>) -> Result<(), PackageError> {
        lane_a::preflight(VENDOR, scope, workspace)
    }

    fn is_earlier_package(&self, out: &Path) -> bool {
        lane_a::is_earlier(out, MANIFEST, "/name")
    }
}
