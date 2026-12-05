//! Lane A (VND-003): the Claude Code plugin in a local-directory
//! marketplace (SRS §5.3 L364, SRC-CLAUDE-MARKET). Lane A owns this module
//! in wave 2 (contract `.arc-verify/phase-2-packages-sdk/contract.md`).
//!
//! Official documentation, read 2026-11-28:
//! - Plugin manifest reference, code.claude.com/docs/en/plugins-reference:
//!   the manifest is `.claude-plugin/plugin.json`; `name` is the only
//!   required key (kebab-case; `claude`, `claude-code` and names starting
//!   `claude-` are reserved). The Fields table names `$schema`, `name`,
//!   `displayName`, `version`, `description`, `author` (`name`, `email`,
//!   `url`), `homepage`, `repository`, `license`, `keywords`, `metadata`,
//!   the directory listing fields, `defaultEnabled`, `engines`,
//!   `dependencies`, `network`, `userConfig`, `types`, `channels` and the
//!   component keys. ARC writes `name`, `version`, `description`, `author`
//!   and `keywords`. "Standard layout": hooks load from `hooks/hooks.json`
//!   with no manifest key; a hooks file "wraps the event map in a top-level
//!   `"hooks"` key", in the shape of `hooks` in `settings.json`.
//! - Create a marketplace, code.claude.com/docs/en/plugin-marketplaces, and
//!   Marketplace reference, code.claude.com/docs/en/plugins/marketplace-reference.md:
//!   a marketplace is a directory with `.claude-plugin/marketplace.json`;
//!   `name`, `owner` (`name` required) and `plugins` are required, and
//!   `$schema`, `description`, `version`, `metadata`,
//!   `forceRemoveDeletedPlugins`, `allowCrossMarketplaceDependenciesOn` and
//!   `renames` are the other top-level keys. A plugin entry requires `name`
//!   and `source`; a relative `source` starts with `./` and resolves from
//!   the marketplace root. ARC's entry is
//!   `{"name": "arc", "source": "./plugins/arc", "description": ...}`.
//!   `arc-local` is not a reserved marketplace name.
//! - Settings reference, code.claude.com/docs/en/settings-reference:
//!   `extraKnownMarketplaces` maps a marketplace name to `{"source": ...}`,
//!   and the `directory` source is "a local filesystem path, with `path`";
//!   `enabledPlugins` maps `plugin-name@marketplace-name` to a Boolean. Both
//!   may appear in any settings file: user `~/.claude/settings.json`,
//!   project `.claude/settings.json`. Entries in a repository's settings
//!   are honoured only after the workspace trust dialog.
//! - Plugin loading reference, code.claude.com/docs/en/plugins/loading.md:
//!   "Claude Code registers each marketplace it doesn't already know"; a
//!   plugin "listed by a relative path in a marketplace you added from a
//!   local path" needs nothing run, "because the plugin loads at session
//!   start", in place, with `CLAUDE_PLUGIN_ROOT` pointing at its source
//!   directory.
//!
//! So the install writes the marketplace directory below `.claude/` in the
//! chosen scope and registers exactly `extraKnownMarketplaces.arc-local`
//! and `enabledPlugins["arc@arc-local"]` in that scope's settings file. It
//! never writes `~/.claude/plugins/` (`known_marketplaces.json`,
//! `installed_plugins.json`, the cache): that state is Claude Code's own.
//! The hook is today's PreToolUse `Bash` hook (`hooks::claude`), run as
//! `arcctl hooks run claude-code`; a missing arcctl exits non-zero, which
//! Claude Code treats as a non-blocking error, so the call runs as
//! submitted.
#[path = "claude_code/json_member.rs"]
mod json_member;
#[path = "claude_code/lane_a.rs"]
pub(super) mod lane_a;
#[cfg(test)]
#[path = "claude_code/tests.rs"]
mod tests;

use super::{
    install_core::{PackageNotice, SettingsEdit},
    registry::{PackageError, PackageFile, PackageFormat},
};
use crate::hooks::Scope;
use arc_ipc::plugins::VendorId;
use json_member::Style;
use lane_a::{AUTHOR, NAME, VERSION};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const VENDOR: VendorId = VendorId::ClaudeCode;
/// The marketplace name; the plugin id is `arc@arc-local`.
pub(crate) const MARKETPLACE: &str = "arc-local";
pub(crate) const MARKETPLACE_FILE: &str = ".claude-plugin/marketplace.json";
pub(crate) const PLUGIN_FILE: &str = "plugins/arc/.claude-plugin/plugin.json";
pub(crate) const HOOKS_FILE: &str = "plugins/arc/hooks/hooks.json";
const SOURCE: &str = "./plugins/arc";
/// The marketplace directory, below `.claude/` in either scope.
const ROOT: &str = ".claude/arc-marketplace";
const SETTINGS: &str = ".claude/settings.json";
const ENABLED: &str = "enabledPlugins";
const MARKETPLACES: &str = "extraKnownMarketplaces";

const MARKETPLACE_KEYS: &[&str] = &[
    "$schema",
    "name",
    "owner",
    "description",
    "version",
    "plugins",
];
const PLUGIN_KEYS: &[&str] = &[
    "$schema",
    "name",
    "displayName",
    "version",
    "description",
    "author",
    "homepage",
    "repository",
    "license",
    "keywords",
    "metadata",
];

fn plugin_id() -> String {
    format!("{NAME}@{MARKETPLACE}")
}

fn hooks() -> Value {
    json!({"hooks": {"PreToolUse": [{
        "matcher": "Bash",
        "hooks": [{"type": "command", "command": lane_a::hook_command(VENDOR)}],
    }]}})
}

fn entry() -> Value {
    json!({
        "name": NAME,
        "source": SOURCE,
        "description": lane_a::HOOK_DESCRIPTION,
    })
}

/// The `extraKnownMarketplaces` value for the marketplace at `root`.
fn marketplace_source(root: &Path) -> String {
    let path = serde_json::to_string(&root.display().to_string()).expect("a path encodes");
    format!(r#"{{"source": {{"source": "directory", "path": {path}}}}}"#)
}

/// Register ARC's two members. A file absent at install (`None`) is
/// written in the created layout, which no insert into an existing file
/// produces, so the uninstall can tell from the install-time state alone
/// whether ARC created it.
fn register(current: Option<&[u8]>, source: &str) -> Result<Vec<u8>, String> {
    let style = match current {
        Some(_) => Style::Added,
        None => Style::Created,
    };
    let one = json_member::insert(current, style, ENABLED, &plugin_id(), "true")?;
    json_member::insert(Some(&one), style, MARKETPLACES, MARKETPLACE, source)
}

/// Revert ARC's two members. The file is removed (`None`) only when it is
/// exactly what the install created from nothing; a file the user already
/// had, even one holding only `{}`, keeps its original bytes (QA blocker 3).
fn unregister(installed: &[u8], source: &str) -> Result<Option<Vec<u8>>, String> {
    if register(None, source)? == installed {
        return Ok(None);
    }
    let one = json_member::remove(installed, MARKETPLACES, MARKETPLACE, source)?;
    json_member::remove(&one, ENABLED, &plugin_id(), "true").map(Some)
}

pub(super) struct Format;

impl PackageFormat for Format {
    fn vendor(&self) -> VendorId {
        VENDOR
    }

    fn files(&self) -> Result<Vec<PackageFile>, PackageError> {
        let marketplace = json!({
            "name": MARKETPLACE,
            "owner": {"name": AUTHOR},
            "description": "ARC's local marketplace: the ARC plugin, which routes builds and tests through the local ARC governor.",
            "plugins": [entry()],
        });
        let plugin = json!({
            "name": NAME,
            "version": VERSION,
            "description": lane_a::HOOK_DESCRIPTION,
            "author": {"name": AUTHOR},
            "keywords": lane_a::KEYWORDS,
        });
        Ok(vec![
            (MARKETPLACE_FILE.into(), lane_a::json_file(&marketplace)),
            (PLUGIN_FILE.into(), lane_a::json_file(&plugin)),
            (HOOKS_FILE.into(), lane_a::json_file(&hooks())),
        ])
    }

    fn validate(&self, files: &[PackageFile]) -> Result<(), PackageError> {
        lane_a::expect_paths(VENDOR, files, &[MARKETPLACE_FILE, PLUGIN_FILE, HOOKS_FILE])?;
        let marketplace = lane_a::object(VENDOR, files, MARKETPLACE_FILE, MARKETPLACE_KEYS)?;
        lane_a::expect(
            VENDOR,
            MARKETPLACE_FILE,
            &marketplace,
            "name",
            &json!(MARKETPLACE),
        )?;
        let ours = marketplace
            .get("plugins")
            .and_then(Value::as_array)
            .is_some_and(|plugins| {
                plugins.len() == 1
                    && plugins[0]["name"] == NAME
                    && plugins[0]["source"] == SOURCE
                    && plugins[0].as_object().is_some_and(|e| {
                        e.keys().all(|k| {
                            ["name", "source", "description", "version"].contains(&k.as_str())
                        })
                    })
            });
        if !ours {
            return Err(PackageError::Refused(format!(
                "PLUGINS_PACKAGE_INVALID\n{MARKETPLACE_FILE} must list exactly ARC's plugin entry (name {NAME}, source {SOURCE}). Nothing was written."
            )));
        }
        let plugin = lane_a::object(VENDOR, files, PLUGIN_FILE, PLUGIN_KEYS)?;
        lane_a::expect(VENDOR, PLUGIN_FILE, &plugin, "name", &json!(NAME))?;
        lane_a::expect_json(VENDOR, files, HOOKS_FILE, &hooks())
    }

    fn install_root(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, PackageError> {
        lane_a::scoped(scope, workspace, ROOT, ROOT)
    }

    fn settings(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
        root: &Path,
    ) -> Result<Vec<SettingsEdit>, PackageError> {
        let path = lane_a::scoped(scope, workspace, SETTINGS, SETTINGS)?;
        let source = marketplace_source(root);
        let undo = source.clone();
        Ok(vec![SettingsEdit {
            path,
            role: "Claude Code settings: ARC's extraKnownMarketplaces.arc-local directory source and enabledPlugins arc@arc-local only",
            install: Box::new(move |current| register(current, &source)),
            uninstall: Box::new(move |installed| unregister(installed, &undo)),
        }])
    }

    fn notice(&self) -> Result<PackageNotice, PackageError> {
        Ok(PackageNotice {
            command: Some(lane_a::hook_command(VENDOR)),
            see: "the JSON event Claude Code sends for each PreToolUse Bash call (session id, tool use id, working directory and tool input).",
            change: "the command of a recognised build or test Bash call, rewritten to run through arcctl hook-exec under the local ARC daemon; every other tool call passes unchanged. Claude Code loads the plugin from the marketplace directory at its next session start.",
        })
    }

    fn preflight(&self, scope: Scope, workspace: Option<&Path>) -> Result<(), PackageError> {
        lane_a::preflight(VENDOR, scope, workspace)
    }

    fn is_earlier_package(&self, out: &Path) -> bool {
        lane_a::is_earlier(out, PLUGIN_FILE, "/name")
    }
}
