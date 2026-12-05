//! Optional usage attribution carried on a job registration (lane B).
//!
//! `StartRequest::Register.usage` and `traffic::JobRequest::Enqueue.usage`
//! are sent only to a daemon that holds `meter::usage::ADVERTISEMENT`; an
//! absent value is omitted, so protocol-1 bytes are unchanged. Raw vendor
//! session and tool-call ids never appear here.
use crate::traffic::fairness::ProjectKey;
use serde::{Deserialize, Serialize};

/// The stored vendor: one per `plugins::VendorId`, with the same wire id.
/// The hook adapter id `claude` (also the event-key digest input) maps to
/// `claude-code`; every other adapter id is its wire id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vendor {
    #[serde(rename = "claude-code")]
    ClaudeCode,
    #[serde(rename = "cursor")]
    Cursor,
    #[serde(rename = "codex")]
    Codex,
    #[serde(rename = "antigravity")]
    Antigravity,
    #[serde(rename = "grok-build")]
    GrokBuild,
    #[serde(rename = "kiro")]
    Kiro,
    #[serde(rename = "qwen-code")]
    QwenCode,
    #[serde(rename = "deepseek-harness")]
    DeepseekHarness,
    #[serde(rename = "pi")]
    Pi,
    #[serde(rename = "command-code")]
    CommandCode,
    #[serde(rename = "opencode")]
    Opencode,
}
impl Vendor {
    /// Every stored vendor, in `plugins::VendorId::ALL` order.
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

    /// The single adapter-id mapping.
    pub fn from_adapter(adapter: &str) -> Option<Self> {
        match adapter {
            "claude" => Some(Self::ClaudeCode),
            "claude-code" => None,
            other => Self::ALL.into_iter().find(|v| v.as_str() == other),
        }
    }
    pub fn as_str(self) -> &'static str {
        self.vendor_id().as_str()
    }
    /// The catalogue vendor with the same wire id.
    pub fn vendor_id(self) -> crate::plugins::VendorId {
        use crate::plugins::VendorId;
        match self {
            Self::ClaudeCode => VendorId::ClaudeCode,
            Self::Cursor => VendorId::Cursor,
            Self::Codex => VendorId::Codex,
            Self::Antigravity => VendorId::Antigravity,
            Self::GrokBuild => VendorId::GrokBuild,
            Self::Kiro => VendorId::Kiro,
            Self::QwenCode => VendorId::QwenCode,
            Self::DeepseekHarness => VendorId::DeepseekHarness,
            Self::Pi => VendorId::Pi,
            Self::CommandCode => VendorId::CommandCode,
            Self::Opencode => VendorId::Opencode,
        }
    }
    /// The stored vendor of a catalogue vendor.
    pub fn from_vendor_id(id: crate::plugins::VendorId) -> Self {
        use crate::plugins::VendorId;
        match id {
            VendorId::ClaudeCode => Self::ClaudeCode,
            VendorId::Cursor => Self::Cursor,
            VendorId::Codex => Self::Codex,
            VendorId::Antigravity => Self::Antigravity,
            VendorId::GrokBuild => Self::GrokBuild,
            VendorId::Kiro => Self::Kiro,
            VendorId::QwenCode => Self::QwenCode,
            VendorId::DeepseekHarness => Self::DeepseekHarness,
            VendorId::Pi => Self::Pi,
            VendorId::CommandCode => Self::CommandCode,
            VendorId::Opencode => Self::Opencode,
        }
    }
}

/// The hook process's own measured time, in whole milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct HookOverheadMs(u64);
impl HookOverheadMs {
    pub fn get(self) -> u64 {
        self.0
    }
}
impl TryFrom<u64> for HookOverheadMs {
    type Error = &'static str;
    fn try_from(value: u64) -> Result<Self, Self::Error> {
        (value <= super::MAX_TIMESTAMP)
            .then_some(Self(value))
            .ok_or("invalid hook overhead")
    }
}
impl From<HookOverheadMs> for u64 {
    fn from(value: HookOverheadMs) -> Self {
        value.0
    }
}

/// An opaque agent-session identity: 64 lowercase hexadecimal digits of the
/// hook's domain-separated SHA-256 digest of the vendor and the raw vendor
/// session id (lane B). Never the raw id or reversible text. Sent only to a
/// daemon holding `meter::usage::ADVERTISEMENT_V2`.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SessionKey(String);
impl SessionKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Debug for SessionKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SessionKey([OPAQUE])")
    }
}
impl TryFrom<String> for SessionKey {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Ok(Self(value))
        } else {
            Err("invalid session key")
        }
    }
}
impl From<SessionKey> for String {
    fn from(value: SessionKey) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<Vendor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_overhead_ms: Option<HookOverheadMs>,
    /// For a registration; an enqueue also carries `project` (fairness).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_key: Option<ProjectKey>,
    /// Only after `meter::usage::ADVERTISEMENT_V2`; omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_key: Option<SessionKey>,
}

#[cfg(test)]
mod vendor_tests {
    use super::Vendor;
    use crate::plugins::VendorId;

    #[test]
    fn every_catalogue_vendor_has_one_stored_vendor_with_its_wire_id() {
        for id in VendorId::ALL {
            let stored = Vendor::from_vendor_id(id);
            assert_eq!(stored.vendor_id(), id);
            assert_eq!(stored.as_str(), id.as_str());
            assert_eq!(
                serde_json::to_value(stored).unwrap(),
                serde_json::json!(id.as_str())
            );
        }
        assert_eq!(Vendor::from_adapter("claude"), Some(Vendor::ClaudeCode));
        assert_eq!(Vendor::from_adapter("qwen-code"), Some(Vendor::QwenCode));
        for unknown in ["claude-code", "Codex", "", "qwen"] {
            assert_eq!(Vendor::from_adapter(unknown), None, "{unknown}");
        }
    }
}
