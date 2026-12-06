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

/// Phase 5 (G-10, R-017; contract, frozen): the kind of one install route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum InstallRouteKind {
    /// The vendor's marketplace search and install.
    Marketplace,
    /// The vendor's public catalogue or registry.
    Catalogue,
    /// ARC's maintained local fallback, `arcctl plugins install <vendor>`.
    Local,
}

/// Whether ARC's entry is submitted to or listed on a marketplace or
/// catalogue route; `not_submitted` claims no listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ListingStatus {
    NotSubmitted,
    Submitted,
    Listed,
}

/// One way to install ARC's adapter for a vendor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct InstallRoute {
    pub kind: InstallRouteKind,
    /// Exactly one route of a descriptor is primary.
    pub primary: bool,
    /// The command (`local`) or the https search/install URL.
    pub command_or_url: String,
    /// The official documentation of a marketplace or catalogue route;
    /// `null` for the local fallback.
    pub citation_url: Option<String>,
    pub listing_status: ListingStatus,
}

/// The local fallback every vendor descriptor carries: this prefix, then
/// the vendor's wire id.
pub const LOCAL_INSTALL_PREFIX: &str = "arcctl plugins install ";
pub const MAX_INSTALL_ROUTES: usize = 4;

impl InstallRoute {
    pub fn is_valid_for(&self, vendor: VendorId) -> bool {
        match self.kind {
            InstallRouteKind::Local => {
                self.command_or_url == format!("{LOCAL_INSTALL_PREFIX}{}", vendor.as_str())
                    && self.citation_url.is_none()
                    && self.listing_status == ListingStatus::NotSubmitted
            }
            InstallRouteKind::Marketplace | InstallRouteKind::Catalogue => {
                url(&self.command_or_url) && self.citation_url.as_deref().is_some_and(url)
            }
        }
    }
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
    /// Phase 5 (G-10, R-017): ordered install routes, served with `info`
    /// only when the request negotiates `plugins.catalogue.info.v1`; absent
    /// (empty) otherwise, so the default reply stays protocol-1 identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub install_routes: Vec<InstallRoute>,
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
            && (self.install_routes.is_empty()
                || (self.install_routes.len() <= MAX_INSTALL_ROUTES
                    && self.install_routes.iter().filter(|r| r.primary).count() == 1
                    && self
                        .install_routes
                        .iter()
                        .filter(|r| r.kind == InstallRouteKind::Local)
                        .count()
                        == 1
                    && self
                        .install_routes
                        .iter()
                        .all(|r| r.is_valid_for(self.vendor_id))))
    }
}

#[cfg(test)]
mod install_route_tests {
    use super::*;

    fn local(vendor: VendorId, primary: bool) -> InstallRoute {
        InstallRoute {
            kind: InstallRouteKind::Local,
            primary,
            command_or_url: format!("{LOCAL_INSTALL_PREFIX}{}", vendor.as_str()),
            citation_url: None,
            listing_status: ListingStatus::NotSubmitted,
        }
    }

    /// Frozen Phase 5 rules: one local fallback naming the vendor, exactly
    /// one primary route, https marketplace routes with a citation, and an
    /// empty list that is omitted from the wire (protocol-1 identical).
    #[test]
    fn install_routes_need_one_local_fallback_one_primary_and_cited_https() {
        let vendor = VendorId::Codex;
        let mut descriptor = crate::plugins::typescript::sample_report().vendors[1]
            .descriptor
            .clone();
        assert_eq!(descriptor.vendor_id, vendor);
        assert!(descriptor.is_valid());
        assert!(serde_json::to_value(&descriptor)
            .unwrap()
            .get("install_routes")
            .is_none());
        descriptor.install_routes = vec![local(vendor, true)];
        assert!(descriptor.is_valid());
        let marketplace = InstallRoute {
            kind: InstallRouteKind::Marketplace,
            primary: false,
            command_or_url: "https://example.invalid/search?q=arc".into(),
            citation_url: Some("https://example.invalid/docs".into()),
            listing_status: ListingStatus::NotSubmitted,
        };
        descriptor.install_routes = vec![marketplace.clone(), local(vendor, true)];
        assert!(descriptor.is_valid());
        let round: AdapterDescriptor =
            serde_json::from_value(serde_json::to_value(&descriptor).unwrap()).unwrap();
        assert_eq!(round, descriptor);
        for routes in [
            vec![marketplace.clone()],
            vec![local(vendor, false)],
            vec![local(VendorId::Pi, true)],
            vec![local(vendor, true), local(vendor, false)],
            vec![
                InstallRoute {
                    citation_url: None,
                    ..marketplace.clone()
                },
                local(vendor, true),
            ],
            vec![
                InstallRoute {
                    command_or_url: "http://example.invalid".into(),
                    ..marketplace
                },
                local(vendor, true),
            ],
        ] {
            descriptor.install_routes = routes;
            assert!(!descriptor.is_valid(), "{:?}", descriptor.install_routes);
        }
    }
}
