//! The test's own oracle of the cited vendor fact table
//! (`docs/requirements/closing.md`, "Vendor fact table"), written
//! independently of the daemon's private table: executable, how version V
//! is documented, and one documented file per scope.
use arc_ipc::plugins::VendorId;

pub enum Version {
    /// `<exe> --version` is documented.
    Query,
    /// No query is documented; V is the npm package manifest's `version`.
    Npm(&'static str),
}

pub struct Vendor {
    pub id: VendorId,
    pub exe: &'static str,
    pub version: Version,
    /// A documented global file, relative to the system root; `None` when
    /// the table documents no global scope.
    pub global: Option<&'static str>,
    /// A documented user file or directory, relative to HOME.
    pub user: Option<&'static str>,
    /// A documented project file, relative to the project root.
    pub project: Option<&'static str>,
}

const fn vendor(
    id: VendorId,
    exe: &'static str,
    version: Version,
    global: Option<&'static str>,
    user: Option<&'static str>,
    project: Option<&'static str>,
) -> Vendor {
    Vendor {
        id,
        exe,
        version,
        global,
        user,
        project,
    }
}

use VendorId as V;
use Version::{Npm, Query};

pub const ALL: [Vendor; 11] = [
    vendor(
        V::ClaudeCode,
        "claude",
        Query,
        Some("Library/Application Support/ClaudeCode/managed-settings.json"),
        Some(".claude/settings.json"),
        Some(".claude/settings.local.json"),
    ),
    vendor(
        V::Codex,
        "codex",
        Npm("@openai/codex"),
        Some("etc/codex/config.toml"),
        Some(".codex/hooks.json"),
        Some(".codex/config.toml"),
    ),
    vendor(
        V::Cursor,
        "agent",
        Query,
        Some("Library/Application Support/Cursor/hooks.json"),
        Some(".cursor/hooks.json"),
        Some(".cursor/hooks.json"),
    ),
    vendor(
        V::Antigravity,
        "agy",
        Query,
        None,
        Some(".gemini/config/hooks.json"),
        Some(".agents/hooks.json"),
    ),
    vendor(
        V::GrokBuild,
        "grok",
        Query,
        Some("etc/grok/managed_config.toml"),
        Some(".grok/hooks/arc.json"),
        Some(".grok/hooks/arc.json"),
    ),
    vendor(
        V::Kiro,
        "kiro-cli",
        Query,
        None,
        Some(".kiro/hooks/"),
        Some(".kiro/hooks/arc.json"),
    ),
    vendor(
        V::QwenCode,
        "qwen",
        Npm("@qwen-code/qwen-code"),
        Some("Library/Application Support/QwenCode/settings.json"),
        Some(".qwen/settings.json"),
        Some(".qwen/settings.json"),
    ),
    vendor(
        V::DeepseekHarness,
        "dsh",
        Npm("@deepseek-ai/dsh"),
        None,
        None,
        None,
    ),
    vendor(
        V::Pi,
        "pi",
        Query,
        None,
        Some(".pi/agent/extensions/"),
        Some(".pi/settings.json"),
    ),
    vendor(
        V::CommandCode,
        "cmd",
        Query,
        None,
        Some(".commandcode/settings.json"),
        Some(".commandcode/settings.local.json"),
    ),
    vendor(
        V::Opencode,
        "opencode",
        Npm("@opencode/cli"),
        Some("Library/Application Support/opencode/opencode.json"),
        Some(".config/opencode/opencode.json"),
        Some(".opencode/opencode.json"),
    ),
];

/// A distinct version per vendor, e.g. `1.4.0` for the fifth.
pub fn version_of(id: VendorId) -> String {
    let index = VendorId::ALL.iter().position(|v| *v == id).unwrap();
    format!("{}.{index}.0", index + 1)
}

pub fn get(id: VendorId) -> &'static Vendor {
    ALL.iter().find(|v| v.id == id).unwrap()
}
