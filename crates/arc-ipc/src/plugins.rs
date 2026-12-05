//! The plugin catalogue `plugins.catalogue.v1` (VND-001, VND-004, AT-PLG-04;
//! SRS §5.2-§5.6, §15.8). One daemon operation serves one record per vendor
//! in [`VendorId::ALL`] order; `arcctl plugins list --json` prints it verbatim
//! and the registered desktop bridge decodes the same record (DEC-003).
//!
//! The daemon detects offline and bounded: documented install locations and
//! manifests, and at most a documented version query on an explicit PATH with
//! a timeout. It never modifies vendor configuration. Rust is the source of
//! truth; `apps/desktop/src/bridge/plugins.generated.ts` is generated from
//! these declarations by [`typescript`]. Constants and decoding alone never
//! advertise or enable a daemon route. The community adapter SDK contract
//! is [`sdk`], exported to `packages/plugin-sdk` by `sdk_typescript`; the
//! verified package update wire is [`package_update`].
mod descriptor;
pub mod health;
pub mod info;
pub mod install_record;
pub mod package_update;
mod report;
pub mod sdk;
#[cfg(test)]
mod sdk_typescript;
pub mod switch;
#[cfg(test)]
mod typescript;
mod vendor;

pub use descriptor::*;
pub use info::{CallToAction, CallToActionKind, CatalogueInfo, OsName};
pub use report::*;
pub use vendor::VendorId;

use serde::{Deserialize, Serialize};

pub const CAPABILITY: &str = "plugins.catalogue.v1";
pub const OPERATION_LIST: &str = "plugins.catalogue.v1.list";
/// Held beside the socket for the daemon lifetime, like `meter.savings.v1`.
pub const ADVERTISEMENT: &str = ".plugins-catalogue-v1";
pub const SCHEMA_VERSION: u32 = 1;
/// Detection did not finish within the daemon's bound, or its record failed
/// validation. No partial record is sent.
pub const ERROR_UNAVAILABLE: &str = "PLUGINS_UNAVAILABLE";
/// Largest accepted `project_root`, in bytes.
pub const MAX_PROJECT_ROOT_BYTES: usize = 4096;
/// Largest accepted request payload, in bytes.
pub const MAX_REQUEST_BYTES: usize = MAX_PROJECT_ROOT_BYTES + 64;
/// Largest accepted report, in bytes (well inside one frame).
pub const MAX_REPORT_BYTES: usize = 256 * 1024;

/// The CLI sends its working directory; the desktop sends none, and project
/// scope is then reported `unavailable` / `project_scope_not_requested`.
/// `catalogue_info: true` asks for each descriptor's [`CatalogueInfo`]; a
/// client sends it only to a daemon holding [`info::ADVERTISEMENT`], and
/// leaves it absent otherwise so a protocol-1 daemon accepts the request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CatalogueRequest {
    #[serde(default)]
    pub project_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalogue_info: Option<bool>,
}

impl CatalogueRequest {
    pub fn wants_info(&self) -> bool {
        self.catalogue_info == Some(true)
    }
    pub fn is_valid(&self) -> bool {
        self.project_root.as_deref().is_none_or(|root| {
            root.len() <= MAX_PROJECT_ROOT_BYTES
                && root.starts_with('/')
                && !root.contains('\0')
                && !root.split('/').any(|part| part == "..")
        })
    }
}

fn decode<T: serde::de::DeserializeOwned>(
    value: &serde_json::Value,
    limit: usize,
) -> Result<T, &'static str> {
    if !value.is_object() || serde_json::to_vec(value).map_or(true, |b| b.len() > limit) {
        return Err(crate::ERROR_INVALID_REQUEST);
    }
    T::deserialize(value).map_err(|_| crate::ERROR_INVALID_REQUEST)
}

pub fn decode_request(value: &serde_json::Value) -> Result<CatalogueRequest, &'static str> {
    let request: CatalogueRequest = decode(value, MAX_REQUEST_BYTES)?;
    request
        .is_valid()
        .then_some(request)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

/// Validate an untrusted reply before it is printed or displayed.
pub fn decode_report(value: &serde_json::Value) -> Result<PluginCatalogueReport, &'static str> {
    let report: PluginCatalogueReport = decode(value, MAX_REPORT_BYTES)?;
    report
        .is_valid()
        .then_some(report)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

#[cfg(test)]
#[path = "plugins/tests.rs"]
mod tests;
