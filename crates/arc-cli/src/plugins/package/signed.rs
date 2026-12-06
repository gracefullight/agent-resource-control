//! Lane C (VND-016): the verified package update. Lane C owns this module
//! in wave 2 (contract `.arc-verify/phase-2-packages-sdk/contract.md`).
//!
//! An ARC package `<dir>` carries, beside it, the checksum manifest
//! `<dir>.arc-manifest.json` and the detached Ed25519 signature
//! `<dir>.arc-manifest.json.sig` (`arc_ipc::plugins::package_update`).
//! `arcctl plugins update <vendor> --package DIR --trusted-keys FILE`
//! verifies both against the user-pinned keys before any write
//! ([`verify`]), then replaces the installed package through the install
//! journal ([`apply`]). A refusal ([`refusal`]) prints
//! `UNTRUSTED_ADAPTER: the package update review failed ({check}).`, names
//! the file or key-file path, says the installed version is unchanged and
//! ends with `Nothing was written.`; it is sent once as
//! `plugins.update.v1.refusal`, and the daemon appends one
//! `security.denied` row. Signatures use `ed25519-dalek` (verification
//! only, the workspace dependency); digests reuse the workspace `sha2`.
//! Nothing is added inside the vendor package.
use super::registry::{self, PackageError, PackageFile};
use crate::hooks::Scope;
use arc_ipc::plugins::{
    package_update::{
        ManifestFile, PackageManifest, UpdateCheck, FORMAT_VERSION, MANIFEST_SUFFIX,
        SIGNATURE_SUFFIX,
    },
    VendorId,
};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    fs, io,
    path::{Component, Path, PathBuf},
    process::ExitCode,
};

mod apply;
mod refusal;
mod verify;

/// Phase 5 seam (contract, frozen): the VND-016 helpers release
/// verification (`crate::release::verify_api`, Lane B) reuses: the pinned
/// key file, the detached Ed25519 review over any signed bytes and the
/// SHA-256 digest. No behaviour of `plugins update` changes.
#[allow(unused_imports)] // Called by Lane B's release verification.
pub(crate) mod release_seam {
    pub(crate) use super::verify::{check_detached, load_keys};
    pub(crate) use super::{sha256, Refused};
}

/// One `arcctl plugins update` invocation.
pub(crate) struct UpdateRequest<'a> {
    pub(crate) vendor: VendorId,
    pub(crate) package: &'a Path,
    pub(crate) trusted_keys: &'a Path,
    pub(crate) scope: Scope,
    pub(crate) workspace: Option<&'a Path>,
    pub(crate) dry_run: bool,
}

/// A failed verification: the check, the path it names and the sentence
/// that explains it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) check: UpdateCheck,
    pub(crate) subject: String,
    pub(crate) detail: String,
}

/// `<package>.arc-manifest.json`, beside the package directory.
pub(crate) fn manifest_path(package: &Path) -> PathBuf {
    beside(package, MANIFEST_SUFFIX)
}

/// `<package>.arc-manifest.json.sig`, beside the package directory.
pub(crate) fn signature_path(package: &Path) -> PathBuf {
    beside(package, SIGNATURE_SUFFIX)
}

/// `package` with `suffix` appended to its last component, so the file
/// sits beside the directory: a trailing `/` or `.` is dropped first (QA
/// blocker 4), and a path ending in `..` is named lexically from the
/// current directory.
fn beside(package: &Path, suffix: &str) -> PathBuf {
    let mut dir: PathBuf = package.components().collect();
    if !matches!(dir.components().next_back(), Some(Component::Normal(_))) {
        let absolute = std::path::absolute(&dir).unwrap_or_else(|_| dir.clone());
        dir = PathBuf::new();
        for component in absolute.components() {
            match component {
                Component::ParentDir => {
                    dir.pop();
                }
                Component::CurDir => {}
                other => dir.push(other),
            }
        }
    }
    let mut name = dir.into_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Lower-case hex of `bytes`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The lower-case hex SHA-256 of `bytes`.
pub(crate) fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// `arcctl plugins update`.
pub(crate) fn update(request: &UpdateRequest<'_>) -> ExitCode {
    match run(request) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The checksum manifest of `files` (`plugins package --with-manifest`):
/// every file with its SHA-256, in path order.
pub(crate) fn manifest(
    vendor: VendorId,
    files: &[PackageFile],
) -> Result<PackageManifest, PackageError> {
    let mut entries: Vec<ManifestFile> = files
        .iter()
        .map(|(path, bytes)| ManifestFile {
            path: path.clone(),
            sha256: sha256(bytes),
        })
        .collect();
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(PackageManifest {
        format_version: FORMAT_VERSION,
        vendor,
        files: entries,
    })
}

/// Verify `package` against its manifest, its signature and the keys
/// pinned in `key_file`; the verified files on success.
pub(crate) fn verify(
    package: &Path,
    vendor: VendorId,
    keys: &arc_ipc::plugins::package_update::TrustedKeys,
    key_file: &Path,
) -> Result<verify::Verified, Refused> {
    verify::verify(package, vendor, keys, key_file)
}

/// The scope rules of `arcctl hooks install`.
fn check_scope(scope: Scope, workspace: Option<&Path>) -> Result<(), String> {
    match (scope, workspace) {
        (Scope::Workspace, Some(dir)) if dir.is_absolute() && dir.is_dir() => Ok(()),
        (Scope::Workspace, _) => {
            Err("A workspace scope requires an existing absolute --workspace directory.".into())
        }
        (Scope::User, Some(_)) => Err("--workspace is only valid for workspace scope.".into()),
        (Scope::User, None) => Ok(()),
    }
}

fn scope_text(scope: Scope, workspace: Option<&Path>) -> String {
    match (scope, workspace) {
        (Scope::Workspace, Some(dir)) => format!(
            "workspace --workspace {}",
            crate::hooks::install_notice::quote(&dir.display().to_string())
        ),
        _ => "user".to_owned(),
    }
}

/// The installed ARC package at `root`, which must pass the format's
/// validation before ARC replaces it.
fn installed(
    format: &dyn registry::PackageFormat,
    request: &UpdateRequest<'_>,
    root: &Path,
) -> Result<Vec<PackageFile>, String> {
    let name = request.vendor.display_name();
    match fs::symlink_metadata(root) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(format!(
                "PLUGINS_UPDATE_NOT_INSTALLED\nNo ARC package for {name} is installed at {}. Install it first with arcctl plugins install {} --scope {}. Nothing was written.",
                root.display(),
                request.vendor.as_str(),
                scope_text(request.scope, request.workspace)
            ))
        }
        Err(error) => {
            return Err(format!(
                "Cannot inspect {}: {error}. Nothing was written.",
                root.display()
            ))
        }
    }
    let files = super::install_core::read_package_dir(root)?;
    format.validate(&files).map_err(|error| {
        format!(
            "{} is not an ARC package ARC can replace ({error}).",
            root.display()
        )
    })?;
    Ok(files)
}

fn run(request: &UpdateRequest<'_>) -> Result<(), String> {
    let format =
        registry::format(request.vendor).ok_or_else(|| registry::unregistered(request.vendor))?;
    check_scope(request.scope, request.workspace)?;
    let root = format
        .install_root(request.scope, request.workspace)
        .map_err(|error| error.to_string())?;
    let previous = installed(format, request, &root)?;
    let keys = verify::load_keys(request.trusted_keys)?;
    let verified = verify::verify(request.package, request.vendor, &keys, request.trusted_keys)
        .map_err(|refused| refusal::refuse(request, &root, &refused))?;
    format.validate(&verified.files).map_err(|error| {
        format!(
            "PLUGINS_UPDATE_REFUSED\nThe signed package {} is not a valid {} package: {error}",
            request.package.display(),
            request.vendor.display_name()
        )
    })?;
    let plan = apply::Plan::new(&root, previous, verified.files);
    let mut text = format!(
        "Verified the {} package update {}: signed by the pinned key {}, {} files match the manifest.\n",
        request.vendor.display_name(),
        request.package.display(),
        verified.key_id,
        plan.next.len()
    );
    text.push_str(&plan.describe());
    eprint!("{text}");
    if request.dry_run {
        eprintln!("Dry run: nothing was written.");
        return Ok(());
    }
    if plan.is_empty() {
        eprintln!("The installed package already holds these bytes; nothing was written.");
        return Ok(());
    }
    apply::apply(&plan, &mut io::stderr())?;
    eprintln!(
        "Updated the ARC package for {} ({} scope) at {}.\nNext step: arcctl plugins health",
        request.vendor.display_name(),
        match request.scope {
            Scope::User => "user",
            Scope::Workspace => "workspace",
        },
        root.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
