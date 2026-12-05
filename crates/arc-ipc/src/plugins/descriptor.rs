//! The AdapterDescriptor and capability declaration (VND-004; SRS §5.2-§5.4).
//! Each capability carries its §5.3 evidence status, and each vendor hook
//! event its own enforcement; a hook ARC does not implement is `unsupported`.
use super::VendorId;
use serde::{Deserialize, Serialize};

/// SRS §5.4 `vendorSurface`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Surface {
    Cli,
    Desktop,
    Ide,
    LocalAgent,
}

/// SRS §5.4 `AdapterCapability`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum AdapterCapability {
    #[serde(rename = "session.open")]
    SessionOpen,
    #[serde(rename = "session.heartbeat")]
    SessionHeartbeat,
    #[serde(rename = "session.close")]
    SessionClose,
    #[serde(rename = "tool.pre")]
    ToolPre,
    #[serde(rename = "tool.post")]
    ToolPost,
    #[serde(rename = "command.rewrite")]
    CommandRewrite,
    #[serde(rename = "command.block")]
    CommandBlock,
    #[serde(rename = "managed.exec")]
    ManagedExec,
    #[serde(rename = "process.owner")]
    ProcessOwner,
    #[serde(rename = "browser.owner")]
    BrowserOwner,
    #[serde(rename = "worktree.owner")]
    WorktreeOwner,
    #[serde(rename = "conversation.inventory")]
    ConversationInventory,
    #[serde(rename = "conversation.delete")]
    ConversationDelete,
}

/// SRS §5.3: the evidence an ARC adapter capability has reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum CapabilityStatus {
    Documented,
    ContractTest,
    RuntimeSmoke,
    IntegrationPass,
    ReleaseEligible,
}

/// SRS §5.2 per-event-path grade, plus `unsupported` for a vendor hook event
/// ARC does not implement (VND-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Enforcement {
    Managed,
    Rewrite,
    Guard,
    Observe,
    Excluded,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CapabilityDeclaration {
    pub name: AdapterCapability,
    pub status: CapabilityStatus,
}

/// One documented vendor hook event and ARC's enforcement on that path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct EventPath {
    pub event: String,
    pub enforcement: Enforcement,
}

/// Inclusive dotted-numeric host versions that named passing tests exercise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct VersionRange {
    pub minimum: String,
    pub maximum: String,
}

/// A listing URL and the official source that documents it. Absent unless
/// both are known; a view then shows the link as unavailable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct MarketplaceLink {
    pub url: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AdapterDescriptor {
    pub vendor_id: VendorId,
    pub display_name: String,
    pub surface: Surface,
    /// Absent for a vendor ARC has no adapter for.
    #[serde(deserialize_with = "crate::jobs::required_option")]
    pub adapter_version: Option<String>,
    #[serde(deserialize_with = "crate::jobs::required_option")]
    pub supported_host_versions: Option<VersionRange>,
    pub capabilities: Vec<CapabilityDeclaration>,
    pub event_paths: Vec<EventPath>,
    #[serde(deserialize_with = "crate::jobs::required_option")]
    pub marketplace_link: Option<MarketplaceLink>,
    pub minimum_protocol_version: u32,
    /// Served only when the request negotiates `plugins.catalogue.info.v1`;
    /// absent from the default reply, which stays protocol-1 identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<super::CatalogueInfo>,
}

pub const MAX_TEXT_BYTES: usize = 128;
pub const MAX_URL_BYTES: usize = 512;
pub const MAX_CAPABILITIES: usize = 13;
pub const MAX_EVENT_PATHS: usize = 32;

pub(super) fn text(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_TEXT_BYTES && value.chars().all(|c| !c.is_control())
}

fn version(value: &str) -> bool {
    value.len() <= 32
        && value
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

fn url(value: &str) -> bool {
    value.len() <= MAX_URL_BYTES
        && value.starts_with("https://")
        && value.chars().all(|c| c.is_ascii_graphic())
}

impl VersionRange {
    pub fn is_valid(&self) -> bool {
        version(&self.minimum) && version(&self.maximum)
    }
}

impl AdapterDescriptor {
    pub fn is_valid(&self) -> bool {
        let unique_capabilities = self
            .capabilities
            .iter()
            .enumerate()
            .all(|(i, c)| self.capabilities[..i].iter().all(|o| o.name != c.name));
        let unique_events = self
            .event_paths
            .iter()
            .enumerate()
            .all(|(i, e)| self.event_paths[..i].iter().all(|o| o.event != e.event));
        self.display_name == self.vendor_id.display_name()
            && self.adapter_version.as_deref().is_none_or(version)
            && self
                .supported_host_versions
                .as_ref()
                .is_none_or(VersionRange::is_valid)
            && self.capabilities.len() <= MAX_CAPABILITIES
            && unique_capabilities
            && self.event_paths.len() <= MAX_EVENT_PATHS
            && unique_events
            && self.event_paths.iter().all(|e| text(&e.event))
            && self
                .marketplace_link
                .as_ref()
                .is_none_or(|l| url(&l.url) && url(&l.source))
            && self.minimum_protocol_version == crate::PROTOCOL_VERSION
            && self
                .info
                .as_ref()
                .is_none_or(|info| info.is_valid(self.adapter_version.is_some()))
    }
}
