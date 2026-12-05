//! Lane A (VND-003): the Antigravity plugin (SRS §5.3 L366,
//! SRC-ANTIGRAVITY). Lane A owns this module in wave 2 (contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`).
//!
//! Official documentation, read 2026-11-28:
//! - Build plugins, antigravity.google/docs/build-plugins: "Every plugin
//!   requires a plugin.json manifest at `<plugin-root>/plugin.json`"; the
//!   official schema https://antigravity.google/schemas/v1/plugin.json
//!   (read 2026-11-28) requires `name` (`^[a-zA-Z0-9_-]+$`), sets
//!   `additionalProperties: false`, and recognizes `$schema`, `name`,
//!   `displayName` (alias `display_name`), `description`, `version`,
//!   `disabled`, `logo`, `suggestedPrompts` (alias `suggested_prompts`),
//!   `skills`, `author` (a string, or `name`/`email`/`url`), `homepage`,
//!   `repository`, `license`, `keywords`, `extensions` and the deprecated
//!   `source`/`sourcePath`/`source_path`. ARC writes only `$schema`, `name`,
//!   `displayName`, `version`, `description`, `author` and `keywords`, and
//!   validates against that subset.
//! - Lifecycle hooks live in `<plugin-root>/hooks.json`: "Each top-level key
//!   in hooks.json is a named hook group mapping to lifecycle event
//!   arrays", PreToolUse wrapping handlers in `{"matcher", "hooks"}`;
//!   command hooks "run with their working directory (cwd) set to
//!   `<plugin-root>`, receive event context as JSON on stdin", and "Any
//!   non-zero exit code is logged as a hook execution error and ignored
//!   (failing open)". PreToolUse may return `"overwrite": {...}` to rewrite
//!   arguments. ARC's group `arc-hook` matches `run_command` and runs
//!   `arcctl hooks run antigravity`, today's adapter (`hooks` Antigravity),
//!   which takes the build's directory from the call's `Cwd` argument, not
//!   from the hook's working directory.
//! - Plugins, antigravity.google/docs/plugins, "Manual plugin
//!   installation": "Workspace level: Place your plugin folder in
//!   `.agents/plugins/` at the root of your workspace"; "Global level: Place
//!   your plugin folder in `~/.gemini/config/plugins/`." So the install
//!   writes `arc/` there and edits no settings file.
use super::{
    claude_code::lane_a::{self, AUTHOR, NAME, VERSION},
    install_core::PackageNotice,
    registry::{PackageError, PackageFile, PackageFormat},
};
use crate::hooks::Scope;
use arc_ipc::plugins::VendorId;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const VENDOR: VendorId = VendorId::Antigravity;
pub(crate) const MANIFEST: &str = "plugin.json";
pub(crate) const HOOKS: &str = "hooks.json";
const SCHEMA: &str = "https://antigravity.google/schemas/v1/plugin.json";
const USER_ROOT: &str = ".gemini/config/plugins/arc";
const WORKSPACE_ROOT: &str = ".agents/plugins/arc";
const KEYS: &[&str] = &[
    "$schema",
    "name",
    "displayName",
    "description",
    "version",
    "disabled",
    "suggestedPrompts",
    "author",
    "homepage",
    "repository",
    "license",
    "keywords",
];

fn hooks() -> Value {
    json!({"arc-hook": {"PreToolUse": [{
        "matcher": "run_command",
        "hooks": [{"type": "command", "command": lane_a::hook_command(VENDOR)}],
    }]}})
}

pub(super) struct Format;

impl PackageFormat for Format {
    fn vendor(&self) -> VendorId {
        VENDOR
    }

    fn files(&self) -> Result<Vec<PackageFile>, PackageError> {
        let manifest = json!({
            "$schema": SCHEMA,
            "name": NAME,
            "displayName": "ARC",
            "version": VERSION,
            "description": lane_a::HOOK_DESCRIPTION,
            "author": {"name": AUTHOR},
            "keywords": lane_a::KEYWORDS,
        });
        Ok(vec![
            (MANIFEST.into(), lane_a::json_file(&manifest)),
            (HOOKS.into(), lane_a::json_file(&hooks())),
        ])
    }

    fn validate(&self, files: &[PackageFile]) -> Result<(), PackageError> {
        lane_a::expect_paths(VENDOR, files, &[MANIFEST, HOOKS])?;
        let manifest = lane_a::object(VENDOR, files, MANIFEST, KEYS)?;
        lane_a::expect(VENDOR, MANIFEST, &manifest, "name", &json!(NAME))?;
        lane_a::expect_json(VENDOR, files, HOOKS, &hooks())
    }

    fn install_root(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, PackageError> {
        lane_a::scoped(scope, workspace, USER_ROOT, WORKSPACE_ROOT)
    }

    fn notice(&self) -> Result<PackageNotice, PackageError> {
        Ok(PackageNotice {
            command: Some(lane_a::hook_command(VENDOR)),
            see: "the JSON event Antigravity sends for each PreToolUse run_command call (conversation id, step index, command line, working directory and the other arguments).",
            change: "the CommandLine of a recognised build or test run_command call, overwritten to run through arcctl hook-exec under the local ARC daemon; the decision is allow, so Antigravity's own permission policy still decides, and every other tool call passes unchanged.",
        })
    }

    fn preflight(&self, scope: Scope, workspace: Option<&Path>) -> Result<(), PackageError> {
        lane_a::preflight(VENDOR, scope, workspace)
    }

    fn is_earlier_package(&self, out: &Path) -> bool {
        lane_a::is_earlier(out, MANIFEST, "/name")
    }
}
