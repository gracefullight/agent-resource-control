//! The hook-only local fallback (Phase 5, G-10 items 1 and 5, R-017 items
//! 1-2): `arcctl plugins install|uninstall <vendor>` for the four vendors
//! with no package format (cursor, grok-build, kiro, command-code).
//!
//! Install delegates to the existing transactional `arcctl hooks install`
//! route for that vendor and scope: the same permission notice and trust
//! review before any write, the same journal and rollback, and the same
//! `--dry-run`. `--package` is refused, because these vendors have no
//! package. Uninstall delegates to `arcctl hooks uninstall`, which removes
//! only ARC's own hook entry; then the vendor's ARC lock sidecars that the
//! install notice names (role "ARC lock sidecar") are removed when they
//! are empty and no ARC entry remains, under an exclusive non-blocking
//! `flock`, so the undo leaves HOME as it was. A contended or non-empty
//! sidecar (the Cursor owner record) is kept. Nothing else is touched.
use crate::hooks::{
    cursor::GradeArg,
    registry::{hook_scan::HookScan, NoticeRequest},
    HooksCommand, Scope, Vendor,
};
use arc_ipc::plugins::VendorId;
use std::{
    fs::{self, OpenOptions},
    os::unix::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
    process::ExitCode,
};

/// The role prefix the hook installers give their lock sidecar in the
/// install notice.
const LOCK_ROLE: &str = "ARC lock sidecar";

/// The vendors with no package format, whose local fallback is their hook.
pub(crate) const fn is_hook_only(vendor: VendorId) -> bool {
    matches!(
        vendor,
        VendorId::Cursor | VendorId::GrokBuild | VendorId::Kiro | VendorId::CommandCode
    )
}

fn scope_text(scope: Scope, workspace: Option<&Path>) -> String {
    match (scope, workspace) {
        (Scope::Workspace, Some(dir)) => format!(
            "workspace --workspace {}",
            crate::hooks::install_notice::quote(&dir.display().to_string())
        ),
        (Scope::Workspace, None) => "workspace".to_owned(),
        (Scope::User, _) => "user".to_owned(),
    }
}

/// `arcctl plugins install <vendor>` for a hook-only vendor.
pub(crate) fn install(
    vendor: VendorId,
    scope: Scope,
    workspace: Option<&Path>,
    package: Option<&Path>,
    dry_run: bool,
) -> ExitCode {
    if let Some(dir) = package {
        eprintln!(
            "PLUGINS_INSTALL_PACKAGE_UNSUPPORTED\n{name} has no ARC package format, so --package {dir} cannot be installed. \
Run arcctl plugins install {id} without --package: it installs ARC's {name} hook entry. Nothing was written.",
            name = vendor.display_name(),
            dir = crate::hooks::install_notice::quote(&dir.display().to_string()),
            id = vendor.as_str(),
        );
        return ExitCode::FAILURE;
    }
    let code = crate::hooks::run(HooksCommand::Install {
        vendor: Vendor::from_id(vendor),
        scope,
        workspace: workspace.map(Path::to_path_buf),
        dry_run,
        grade: GradeArg::default(),
    });
    if code == ExitCode::SUCCESS && !dry_run {
        eprintln!(
            "Undo: arcctl plugins uninstall {} --scope {}",
            vendor.as_str(),
            scope_text(scope, workspace)
        );
    }
    code
}

/// ARC's hook entry is (or may be) present: an unreadable settings file is
/// left to the hooks uninstall, which refuses it with its own message.
fn entry_present(vendor: VendorId, scope: Scope, workspace: Option<&Path>) -> Option<PathBuf> {
    let adapter = Vendor::from_id(vendor).adapter();
    let settings = adapter.hook_settings(scope, workspace)?;
    match adapter.scan_hook(&settings) {
        HookScan::NotInstalled => None,
        HookScan::Unreadable | HookScan::Installed { .. } => Some(settings),
    }
}

/// The vendor's ARC lock sidecars that exist now as empty regular files.
fn idle_sidecars(vendor: VendorId, scope: Scope, workspace: Option<&Path>) -> Vec<PathBuf> {
    let request = NoticeRequest {
        scope,
        workspace,
        executable: "arcctl",
        guard: false,
    };
    let Ok(facts) = Vendor::from_id(vendor).adapter().notice(&request) else {
        return Vec::new();
    };
    facts
        .files
        .into_iter()
        .filter(|(_, role)| role.starts_with(LOCK_ROLE))
        .map(|(path, _)| path)
        .filter(|path| {
            fs::symlink_metadata(path)
                .is_ok_and(|meta| meta.file_type().is_file() && meta.len() == 0)
        })
        .collect()
}

/// Remove an empty lock sidecar while holding its exclusive lock, so no
/// ARC installer is inside its window; a contended, replaced or non-empty
/// sidecar is kept. Whether it was removed.
fn remove_idle(path: &Path) -> bool {
    let Ok(file) = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    else {
        return false;
    };
    // SAFETY: the descriptor is open and owned by `file` through the call.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return false;
    }
    let same = match (file.metadata(), fs::symlink_metadata(path)) {
        (Ok(open), Ok(named)) => {
            open.dev() == named.dev() && open.ino() == named.ino() && open.len() == 0
        }
        _ => false,
    };
    let removed = same && fs::remove_file(path).is_ok();
    // SAFETY: as above; the lock is released before the file closes.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) };
    removed
}

/// `arcctl plugins uninstall <vendor>` for a hook-only vendor.
pub(crate) fn uninstall(
    vendor: VendorId,
    scope: Scope,
    workspace: Option<&Path>,
    dry_run: bool,
) -> ExitCode {
    let name = vendor.display_name();
    let id = vendor.as_str();
    let entry = entry_present(vendor, scope, workspace);
    let sidecars = idle_sidecars(vendor, scope, workspace);
    if entry.is_none() && sidecars.is_empty() {
        // The `setup uninstall` skip line of an absent package.
        eprintln!(
            "No ARC package for {name} is installed: {name} is hook-only and no ARC hook entry is installed in {} scope; nothing was changed.",
            scope_text(scope, workspace)
        );
        return ExitCode::SUCCESS;
    }
    if dry_run {
        let mut text = format!("Dry run: arcctl plugins uninstall {id} would remove");
        if let Some(settings) = &entry {
            text.push_str(&format!(
                " ARC's {name} hook entry from {} (arcctl hooks uninstall {id} --scope {})",
                settings.display(),
                scope_text(scope, workspace)
            ));
        }
        for (index, path) in sidecars.iter().enumerate() {
            let joiner = if index == 0 && entry.is_some() {
                " and"
            } else if index == 0 {
                ""
            } else {
                ","
            };
            text.push_str(&format!(
                "{joiner} ARC's empty lock sidecar {}",
                path.display()
            ));
        }
        eprintln!("{text}. Nothing was written.");
        return ExitCode::SUCCESS;
    }
    if entry.is_some() {
        let code = crate::hooks::run(HooksCommand::Uninstall {
            vendor: Vendor::from_id(vendor),
            scope,
            workspace: workspace.map(Path::to_path_buf),
        });
        if code != ExitCode::SUCCESS {
            return code;
        }
        if entry_present(vendor, scope, workspace).is_some() {
            eprintln!(
                "PLUGINS_UNINSTALL_INCOMPLETE\nARC's {name} hook entry is still present; check arcctl plugins health and retry arcctl plugins uninstall {id}."
            );
            return ExitCode::FAILURE;
        }
    }
    for path in idle_sidecars(vendor, scope, workspace) {
        if remove_idle(&path) {
            eprintln!("Removed ARC's unused lock sidecar {}.", path.display());
        }
    }
    eprintln!(
        "Removed the ARC hook for {name} ({} scope); other hooks and settings are unchanged.",
        scope_text(scope, workspace)
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exactly the four vendors without a package format take the hook
    /// route, the same four the package registry leaves unregistered.
    #[test]
    fn hook_only_vendors_are_the_unregistered_ones() {
        for vendor in VendorId::ALL {
            assert_eq!(
                is_hook_only(vendor),
                super::super::registry::format(vendor).is_none(),
                "{vendor:?}"
            );
        }
    }

    /// An empty sidecar is removed under its lock; a non-empty one (an
    /// owner record) and a symlink are kept.
    #[test]
    fn only_an_empty_regular_sidecar_is_removed() {
        let dir = std::env::temp_dir().join(format!(
            "arc-hook-route-{}-{}",
            std::process::id(),
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::create_dir_all(&dir).unwrap();
        let empty = dir.join("empty.lock");
        fs::write(&empty, b"").unwrap();
        let owner = dir.join("owner.lock");
        fs::write(&owner, b"{\"owner\":1}").unwrap();
        let link = dir.join("link.lock");
        std::os::unix::fs::symlink(&empty, &link).unwrap();
        assert!(!remove_idle(&owner));
        assert!(!remove_idle(&link));
        assert!(remove_idle(&empty));
        assert!(!empty.exists() && owner.exists());
        assert!(!remove_idle(&dir.join("absent.lock")));
        fs::remove_dir_all(&dir).unwrap();
    }
}
