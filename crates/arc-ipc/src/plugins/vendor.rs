//! The eleven SRS §5.3 vendors, in catalogue order. Ids are stable wire
//! values; `claude-code`, `codex` and `cursor` match the hook adapters.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum VendorId {
    ClaudeCode,
    Codex,
    Cursor,
    Antigravity,
    GrokBuild,
    Kiro,
    QwenCode,
    DeepseekHarness,
    Pi,
    CommandCode,
    Opencode,
}

impl VendorId {
    /// Every vendor, in the fixed report order.
    pub const ALL: [Self; 11] = [
        Self::ClaudeCode,
        Self::Codex,
        Self::Cursor,
        Self::Antigravity,
        Self::GrokBuild,
        Self::Kiro,
        Self::QwenCode,
        Self::DeepseekHarness,
        Self::Pi,
        Self::CommandCode,
        Self::Opencode,
    ];

    /// The stable wire id.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
            Self::Antigravity => "antigravity",
            Self::GrokBuild => "grok-build",
            Self::Kiro => "kiro",
            Self::QwenCode => "qwen-code",
            Self::DeepseekHarness => "deepseek-harness",
            Self::Pi => "pi",
            Self::CommandCode => "command-code",
            Self::Opencode => "opencode",
        }
    }

    /// The vendor's product name as SRS §5.3 writes it. Views render it
    /// unchanged; no view keeps its own name table.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::Cursor => "Cursor",
            Self::Antigravity => "Antigravity",
            Self::GrokBuild => "Grok Build",
            Self::Kiro => "Kiro",
            Self::QwenCode => "Qwen Code",
            Self::DeepseekHarness => "DeepSeek Harness",
            Self::Pi => "Pi",
            Self::CommandCode => "Command Code",
            Self::Opencode => "OpenCode",
        }
    }
}
