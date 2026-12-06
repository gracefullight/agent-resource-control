//! Assembly of the plugin catalogue: for each vendor in `VendorId::ALL`
//! order, offline detection (Lane A, [`detection`]), the descriptor and
//! capability declaration (Lane B, [`descriptors`]) and the deterministic
//! coverage resolution over both (Lane B, [`downgrade`]).
use arc_ipc::plugins::{
    Observation, PluginCatalogueReport, VendorId, VendorRecord, SCHEMA_VERSION,
};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

pub(crate) mod descriptors;
pub(crate) mod detection;
pub(crate) mod downgrade;

/// Whole-assembly bound; a reply after it is `PLUGINS_UNAVAILABLE`.
pub(crate) const DEADLINE: Duration = Duration::from_secs(20);
/// Bound of one documented version query, on the explicit PATH only.
pub(crate) const VERSION_QUERY_TIMEOUT: Duration = Duration::from_secs(2);
pub(crate) const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

/// Explicit daemon configuration naming the directory documented global
/// locations (`/etc/...`, `/Library/...`) are resolved under; `/` when unset
/// or relative. A fixture daemon sets it so it never reads the host's files.
pub(crate) const SYSTEM_ROOT: &str = "ARC_PLUGINS_SYSTEM_ROOT";

/// Everything detection may read: the daemon's own HOME and PATH, the
/// configured system root and the request's validated project root. Nothing
/// else from the environment.
#[derive(Debug, Clone)]
pub(crate) struct Context {
    pub(crate) home: Option<PathBuf>,
    pub(crate) path: Option<OsString>,
    pub(crate) system_root: PathBuf,
    pub(crate) project_root: Option<PathBuf>,
    pub(crate) version_query_timeout: Duration,
    /// Whether the request negotiated `plugins.catalogue.info.v1` (Lane C).
    pub(crate) include_info: bool,
    /// Each vendor's switch in `VendorId::ALL` order, read by the caller
    /// (Lane A); a missing entry is `unavailable`, never a guessed value.
    pub(crate) enabled: Vec<Observation<bool>>,
}

impl Context {
    pub(crate) fn from_environment(project_root: Option<&str>) -> Self {
        Self {
            home: std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|home| home.is_absolute()),
            path: std::env::var_os("PATH"),
            system_root: std::env::var_os(SYSTEM_ROOT)
                .map(PathBuf::from)
                .filter(|root| root.is_absolute())
                .unwrap_or_else(|| PathBuf::from("/")),
            project_root: project_root.map(PathBuf::from),
            version_query_timeout: VERSION_QUERY_TIMEOUT,
            include_info: false,
            enabled: Vec::new(),
        }
    }

    /// The caller's reading of `vendor`'s switch.
    pub(crate) fn enabled(&self, vendor: VendorId) -> Observation<bool> {
        VendorId::ALL
            .iter()
            .position(|id| *id == vendor)
            .and_then(|index| self.enabled.get(index).cloned())
            .unwrap_or_else(downgrade::unobserved)
    }

    pub(crate) fn project_root(&self) -> Option<&Path> {
        self.project_root.as_deref()
    }
}

pub(crate) fn assemble(context: &Context) -> PluginCatalogueReport {
    let vendors = VendorId::ALL
        .iter()
        .map(|vendor| {
            let mut descriptor = descriptors::descriptor(*vendor);
            if context.include_info {
                descriptor.info = descriptors::catalogue_info(*vendor);
                // Phase 5 (G-10, R-017): routes travel with the negotiated info.
                descriptor.install_routes = descriptors::install_routes(*vendor);
            }
            let detections = detection::detect(*vendor, context);
            let resolution = downgrade::resolve(&descriptor, &detections, context.enabled(*vendor));
            VendorRecord {
                descriptor,
                detections,
                mode: resolution.mode,
                mode_reason: resolution.mode_reason,
                enabled: resolution.enabled,
                connected: resolution.connected,
                local_hook_supported: resolution.local_hook_supported,
                policy_coverage: resolution.policy_coverage,
            }
        })
        .collect();
    PluginCatalogueReport {
        schema_version: SCHEMA_VERSION,
        vendors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The assembled record names each vendor once in `VendorId::ALL` order
    /// and passes the same validation the CLI and the desktop apply. The
    /// system root is an empty fixture directory, so no host file is read.
    #[test]
    fn assembly_is_one_valid_record_per_vendor_in_fixed_order() {
        let root =
            std::env::temp_dir().join(format!("arc-plugins-assembly-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let context = Context {
            home: None,
            path: Some(OsString::new()),
            system_root: root.clone(),
            project_root: None,
            version_query_timeout: VERSION_QUERY_TIMEOUT,
            include_info: false,
            enabled: Vec::new(),
        };
        let report = assemble(&context);
        std::fs::remove_dir(&root).unwrap();
        assert!(report.is_valid());
        let ids: Vec<_> = report.vendors.iter().map(VendorRecord::vendor_id).collect();
        assert_eq!(ids, VendorId::ALL);
        let wire = serde_json::json!(report);
        assert!(arc_ipc::plugins::decode_report(&wire).is_ok());
    }
}
