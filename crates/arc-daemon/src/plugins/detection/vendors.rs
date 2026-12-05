//! The documented install locations of the eleven vendors, transcribed from
//! the cited vendor fact table in `docs/requirements/closing.md`
//! ("Phase 2 vendor catalogue and long leases"). A scope the table marks
//! "not documented" or "not verified" is `None` and never reported. Paths
//! are relative: global ones to the system root, user ones to HOME and
//! project ones to the request's project root.
use arc_ipc::plugins::VendorId;

/// One documented location.
#[derive(Debug, Clone, Copy)]
pub(super) enum Entry {
    /// A configuration file or manifest; `.json` files must parse.
    File(&'static str),
    /// A documented directory, present when it is a directory.
    Dir(&'static str),
    /// `dir/*.ext`: present when the directory holds such a file.
    Glob(&'static str, &'static str),
}

/// How version V is obtained from a resolved executable.
#[derive(Debug, Clone, Copy)]
pub(super) enum VersionSource {
    /// The documented version query, e.g. `claude --version`.
    Query(&'static [&'static str]),
    /// No query is documented: the `version` of the documented npm package
    /// manifest beside the executable. No query is ever run.
    NpmManifest(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Spec {
    /// Executable names, in preference order.
    pub(super) executables: &'static [&'static str],
    pub(super) version: VersionSource,
    pub(super) global: Option<&'static [Entry]>,
    /// The user scope is always reported: an executable under HOME is a
    /// user install even when no user configuration file is documented.
    pub(super) user: &'static [Entry],
    pub(super) project: Option<&'static [Entry]>,
}

use Entry::{Dir, File, Glob};
const VERSION: VersionSource = VersionSource::Query(&["--version"]);

pub(super) fn spec(vendor: VendorId) -> Spec {
    match vendor {
        VendorId::ClaudeCode => Spec {
            executables: &["claude"],
            version: VERSION,
            global: Some(&[File(
                "Library/Application Support/ClaudeCode/managed-settings.json",
            )]),
            user: &[File(".claude/settings.json")],
            project: Some(&[
                File(".claude/settings.json"),
                File(".claude/settings.local.json"),
            ]),
        },
        VendorId::Codex => Spec {
            executables: &["codex"],
            version: VersionSource::NpmManifest("@openai/codex"),
            global: Some(&[File("etc/codex/hooks.json"), File("etc/codex/config.toml")]),
            user: &[File(".codex/hooks.json"), File(".codex/config.toml")],
            project: Some(&[File(".codex/hooks.json"), File(".codex/config.toml")]),
        },
        VendorId::Cursor => Spec {
            executables: &["agent"],
            version: VERSION,
            global: Some(&[File("Library/Application Support/Cursor/hooks.json")]),
            user: &[File(".cursor/hooks.json")],
            project: Some(&[File(".cursor/hooks.json")]),
        },
        VendorId::Antigravity => Spec {
            executables: &["agy"],
            version: VERSION,
            global: None,
            user: &[File(".gemini/config/hooks.json")],
            project: Some(&[File(".agents/hooks.json")]),
        },
        VendorId::GrokBuild => Spec {
            executables: &["grok"],
            version: VERSION,
            global: Some(&[File("etc/grok/managed_config.toml")]),
            user: &[File(".grok/config.toml"), Glob(".grok/hooks", "json")],
            project: Some(&[Glob(".grok/hooks", "json")]),
        },
        VendorId::Kiro => Spec {
            executables: &["kiro-cli"],
            version: VERSION,
            global: None,
            user: &[Dir(".kiro/hooks")],
            project: Some(&[Glob(".kiro/hooks", "json")]),
        },
        VendorId::QwenCode => Spec {
            executables: &["qwen"],
            version: VersionSource::NpmManifest("@qwen-code/qwen-code"),
            global: Some(&[File("Library/Application Support/QwenCode/settings.json")]),
            user: &[File(".qwen/settings.json")],
            project: Some(&[File(".qwen/settings.json")]),
        },
        VendorId::DeepseekHarness => Spec {
            executables: &["dsh"],
            version: VersionSource::NpmManifest("@deepseek-ai/dsh"),
            global: None,
            user: &[],
            project: None,
        },
        VendorId::Pi => Spec {
            executables: &["pi"],
            version: VERSION,
            global: None,
            user: &[File(".pi/agent/settings.json"), Dir(".pi/agent/extensions")],
            project: Some(&[File(".pi/settings.json"), Dir(".pi/extensions")]),
        },
        VendorId::CommandCode => Spec {
            executables: &["cmd", "command-code"],
            version: VERSION,
            global: None,
            user: &[File(".commandcode/settings.json")],
            project: Some(&[
                File(".commandcode/settings.json"),
                File(".commandcode/settings.local.json"),
            ]),
        },
        VendorId::Opencode => Spec {
            executables: &["opencode"],
            version: VersionSource::NpmManifest("@opencode/cli"),
            global: Some(&[File("Library/Application Support/opencode/opencode.json")]),
            user: &[
                File(".config/opencode/opencode.json"),
                Dir(".config/opencode/plugins"),
            ],
            project: Some(&[
                File("opencode.json"),
                File(".opencode/opencode.json"),
                Dir(".opencode/plugins"),
            ]),
        },
    }
}
