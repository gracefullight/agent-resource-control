//! The detection report and the per-vendor record (VND-001, AT-PLG-04,
//! SRS §5.5 step 1 and §15.8). Detection keeps three distinct states per
//! install scope, so a timed-out version query is never "not installed";
//! a field ARC did not observe is `unavailable` with a reason, never false.
use super::{descriptor::text, AdapterDescriptor, VendorId, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};

/// SRS §5.5 step 1 install scopes. A scope the vendor's official
/// documentation does not name is not reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Global,
    User,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum UnavailableReason {
    /// The documented version query did not finish within its timeout.
    Timeout,
    /// A documented manifest exists but could not be read or parsed.
    UnreadableManifest,
    /// The documented version query ran but gave no version.
    VersionQueryFailed,
    /// The request carried no project root (the desktop).
    ProjectScopeNotRequested,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum Detection {
    NotInstalled {
        scope: Scope,
    },
    Installed {
        scope: Scope,
        version: String,
        location: String,
    },
    Unavailable {
        scope: Scope,
        reason: UnavailableReason,
    },
}

impl Detection {
    pub fn scope(&self) -> Scope {
        match self {
            Self::NotInstalled { scope }
            | Self::Installed { scope, .. }
            | Self::Unavailable { scope, .. } => *scope,
        }
    }
    fn is_valid(&self) -> bool {
        match self {
            Self::Installed {
                version, location, ..
            } => {
                text(version)
                    && location.len() <= super::MAX_PROJECT_ROOT_BYTES
                    && location.starts_with('/')
                    && !location.contains('\0')
            }
            Self::Unavailable {
                scope,
                reason: UnavailableReason::ProjectScopeNotRequested,
            } => *scope == Scope::Project,
            Self::NotInstalled { .. } | Self::Unavailable { .. } => true,
        }
    }
}

/// SRS §5.2 grades a view may show for a vendor. Rewrite and Managed are
/// shown only for an adapter, a host version inside the tested range, and
/// a capability an existing passing test proves (AT-PLG-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CoverageMode {
    Managed,
    Rewrite,
    Guard,
    Observe,
}

/// A value ARC observed, or why it has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "availability", rename_all = "snake_case", deny_unknown_fields)]
pub enum Observation<T> {
    Observed { value: T },
    Unavailable { reason: String },
}

impl<T> Observation<T> {
    fn is_valid(&self, value: impl Fn(&T) -> bool) -> bool {
        match self {
            Self::Observed { value: v } => value(v),
            Self::Unavailable { reason } => text(reason),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct VendorRecord {
    pub descriptor: AdapterDescriptor,
    /// At most one entry per scope, in global, user, project order.
    pub detections: Vec<Detection>,
    pub mode: CoverageMode,
    /// Plain reason for `mode`, e.g. "ARC has no adapter for this vendor".
    pub mode_reason: String,
    pub enabled: Observation<bool>,
    pub connected: Observation<bool>,
    pub local_hook_supported: Observation<bool>,
    pub policy_coverage: Observation<String>,
}

impl VendorRecord {
    pub fn vendor_id(&self) -> VendorId {
        self.descriptor.vendor_id
    }
    pub fn is_valid(&self) -> bool {
        let rank = |scope| match scope {
            Scope::Global => 0,
            Scope::User => 1,
            Scope::Project => 2,
        };
        self.descriptor.is_valid()
            && self.detections.len() <= 3
            && self.detections.iter().all(Detection::is_valid)
            && self
                .detections
                .windows(2)
                .all(|w| rank(w[0].scope()) < rank(w[1].scope()))
            && text(&self.mode_reason)
            && self.enabled.is_valid(|_| true)
            && self.connected.is_valid(|_| true)
            && self.local_hook_supported.is_valid(|_| true)
            && self.policy_coverage.is_valid(|v| text(v))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PluginCatalogueReport {
    #[cfg_attr(test, ts(type = "1"))]
    pub schema_version: u32,
    /// Exactly one record per vendor, in `VendorId::ALL` order.
    pub vendors: Vec<VendorRecord>,
}

impl PluginCatalogueReport {
    pub fn is_valid(&self) -> bool {
        self.schema_version == SCHEMA_VERSION
            && self.vendors.len() == VendorId::ALL.len()
            && self
                .vendors
                .iter()
                .zip(VendorId::ALL)
                .all(|(record, id)| record.vendor_id() == id && record.is_valid())
    }
}
