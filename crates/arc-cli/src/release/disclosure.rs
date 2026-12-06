//! NFR-024 item 10 (SRS L2588): every adapter package entry of the release
//! manifest carries that adapter's permission disclosure, and `arcctl
//! release verify` refuses an entry whose disclosure is missing or differs
//! from this arcctl's own.
//!
//! The disclosure is built from the registered package format
//! (`crate::plugins::package_format`), the same source the `arcctl plugins
//! install` notice prints: the hook command, Can see, Can change, and the
//! user-scope package directory and settings registrations it writes.
//! There is no second hand-written copy. Paths below HOME are written
//! `~/`-relative, so a release verifies under another HOME.
use super::{
    model::{refuse, ReleaseManifest, PACKAGED_VENDORS},
    verify_api::{RefusalReason, ReleaseRefusal},
};
use crate::{hooks::Scope, plugins::PackageFormat};
use arc_ipc::plugins::VendorId;
use std::path::Path;

pub(crate) use super::model::PermissionDisclosure;

fn entry_path(vendor: VendorId) -> String {
    format!("adapters/{}", vendor.as_str())
}

/// `path`, `~/`-relative when it is below HOME.
fn shown(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(relative) => format!("~/{}", relative.display()),
        None => path.display().to_string(),
    }
}

/// `vendor`'s disclosure, from its registered package format.
pub(crate) fn of(vendor: VendorId) -> Result<PermissionDisclosure, ReleaseRefusal> {
    let failed = |detail: String| {
        refuse(
            RefusalReason::Completeness,
            entry_path(vendor),
            format!(
                "The {} adapter's permission disclosure cannot be built: {detail}",
                vendor.display_name()
            ),
        )
    };
    let format: &dyn PackageFormat = crate::plugins::package_format(vendor)
        .ok_or_else(|| failed("the vendor has no package format.".to_owned()))?;
    let notice = format.notice().map_err(|e| failed(e.to_string()))?;
    let root = format
        .install_root(Scope::User, None)
        .map_err(|e| failed(e.to_string()))?;
    let settings = format
        .settings(Scope::User, None, &root)
        .map_err(|e| failed(e.to_string()))?;
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let home = home.as_deref();
    let mut writes = vec![format!("{} (package directory)", shown(&root, home))];
    writes.extend(
        settings
            .iter()
            .map(|edit| format!("{} ({})", shown(&edit.path, home), edit.role)),
    );
    Ok(PermissionDisclosure {
        hooks: notice.command,
        can_see: notice.see.to_owned(),
        can_change: notice.change.to_owned(),
        writes,
    })
}

/// Every packaged adapter has an entry whose disclosure is this arcctl's.
pub(crate) fn check(manifest: &ReleaseManifest) -> Result<(), ReleaseRefusal> {
    for vendor in PACKAGED_VENDORS {
        let path = entry_path(vendor);
        let name = vendor.display_name();
        let Some(entry) = manifest.adapters.iter().find(|a| a.vendor == vendor) else {
            return Err(refuse(
                RefusalReason::Completeness,
                path,
                format!("The manifest has no {name} adapter entry; regenerate it with arcctl release manifest."),
            ));
        };
        let Some(found) = &entry.permissions else {
            return Err(refuse(
                RefusalReason::Completeness,
                path,
                format!("The manifest's {name} adapter entry carries no permission disclosure; regenerate it with arcctl release manifest."),
            ));
        };
        if *found != of(vendor)? {
            return Err(refuse(
                RefusalReason::Changed,
                path,
                format!("The manifest's {name} permission disclosure differs from the one this arcctl's install notice prints; do not install a release whose disclosure was altered."),
            ));
        }
    }
    Ok(())
}
