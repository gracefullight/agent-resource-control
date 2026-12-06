//! Phase 5 frozen release verification (NFR-024; contract
//! `.arc-verify/phase-5-install-release/contract.md`). The signature of
//! [`verify_release`] and the types below are frozen; Lane B owns the body.
//! `arcctl release verify` and `arcctl setup install --manifest` (Lane A)
//! call only [`verify_release`].
//!
//! The body delegates to the VND-016 helpers in
//! `crate::plugins::release_seam` (`load_keys`, `check_detached`,
//! `sha256`). The release manifest adds size, version and protocol-major
//! fields beside the per-file SHA-256 in its own type; the package
//! manifest (`arc_ipc::plugins::package_update`) is unchanged, so the
//! `plugin_update` and VND-016 tests are untouched.
use super::{
    disclosure,
    manifest::signature_path,
    model::{
        own_version, refuse, ReleaseManifest, Sbom, FORMAT_VERSION, LOCKFILES, MANIFEST_KIND,
        MAX_METADATA_BYTES, PACKAGED_VENDORS, REQUIRED, SBOM, SBOM_KIND,
    },
    scan,
};
use crate::plugins::release_seam::{check_detached, load_keys, Refused};
use std::{collections::BTreeSet, path::Path};

/// Why a release was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefusalReason {
    /// A listed file's bytes do not match its SHA-256 or size.
    Changed,
    /// A listed file is absent.
    Missing,
    /// A file is present but not listed.
    Extra,
    /// A file or the manifest names another release version.
    Version,
    /// A file or the manifest names another protocol major.
    ProtocolMajor,
    /// The detached signature is missing, malformed, unpinned or invalid.
    Signature,
    /// A required release file (LICENSE, CHANGELOG, SBOM, install guide)
    /// is absent.
    Completeness,
    /// A lockfile pin drifted from the manifest.
    Lockfile,
}

impl RefusalReason {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Missing => "missing",
            Self::Extra => "extra",
            Self::Version => "version",
            Self::ProtocolMajor => "protocol_major",
            Self::Signature => "signature",
            Self::Completeness => "completeness",
            Self::Lockfile => "lockfile",
        }
    }
}

/// A refused release: the reason, the offending path relative to the
/// release directory (or the manifest/signature path) and one actionable
/// sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReleaseRefusal {
    pub(crate) reason: RefusalReason,
    pub(crate) path: String,
    pub(crate) detail: String,
}

/// A verified release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerifiedRelease {
    /// The release version every file and the manifest name.
    pub(crate) version: String,
    /// The protocol major every file and the manifest name.
    pub(crate) protocol_major: u32,
    /// The number of verified files.
    pub(crate) files: usize,
    /// The pinned key that signed the manifest, when a key was given.
    pub(crate) key_id: Option<String>,
}

/// The completeness gate over the listed relative paths: every required
/// release document and every packaged adapter (`adapters/<vendor>/`).
pub(crate) fn completeness<'a>(
    listed: impl Iterator<Item = &'a str> + Clone,
) -> Result<(), ReleaseRefusal> {
    for required in REQUIRED {
        if !listed.clone().any(|path| path == required) {
            return Err(refuse(
                RefusalReason::Completeness,
                required,
                format!("The release has no {required}; a release carries LICENSE, CHANGELOG.md, SBOM.json, INSTALL.md and COMPATIBILITY.md at its root."),
            ));
        }
    }
    for vendor in PACKAGED_VENDORS {
        let prefix = format!("adapters/{}/", vendor.as_str());
        if !listed.clone().any(|path| path.starts_with(&prefix)) {
            return Err(refuse(
                RefusalReason::Completeness,
                format!("adapters/{}", vendor.as_str()),
                format!(
                    "The release has no {} adapter package; write it with arcctl plugins package {} --out <dir>/adapters/{}.",
                    vendor.display_name(),
                    vendor.as_str(),
                    vendor.as_str()
                ),
            ));
        }
    }
    Ok(())
}

fn relative_name(dir: &Path, path: &Path) -> String {
    path.strip_prefix(dir).unwrap_or(path).display().to_string()
}

/// The signature review with a supplied key (VND-016 helpers).
fn check_signature(
    dir: &Path,
    manifest: &Path,
    bytes: &[u8],
    key_file: &Path,
) -> Result<String, ReleaseRefusal> {
    let keys = load_keys(key_file).map_err(|detail| {
        refuse(
            RefusalReason::Signature,
            key_file.display().to_string(),
            detail,
        )
    })?;
    let signature = signature_path(manifest);
    check_detached(&signature, bytes, &keys, key_file).map_err(|refused: Refused| {
        refuse(
            RefusalReason::Signature,
            relative_name(dir, Path::new(&refused.subject)),
            format!(
                "{} No release is installed from an unverified manifest.",
                refused.detail
            ),
        )
    })
}

/// The manifest's own version facts against this arcctl.
fn check_versions(manifest: &ReleaseManifest, shown: &str) -> Result<(), ReleaseRefusal> {
    if manifest.version != own_version() {
        return Err(refuse(
            RefusalReason::Version,
            shown,
            format!(
                "The manifest names release {}, but this arcctl is {}; verify with the arcctl of that release.",
                manifest.version,
                own_version()
            ),
        ));
    }
    if manifest.protocol_major != arc_ipc::PROTOCOL_VERSION {
        return Err(refuse(
            RefusalReason::ProtocolMajor,
            shown,
            format!(
                "The manifest names protocol major {}, but this arcctl speaks {}.",
                manifest.protocol_major,
                arc_ipc::PROTOCOL_VERSION
            ),
        ));
    }
    for source in &manifest.version_sources {
        if source.version != manifest.version {
            return Err(refuse(
                RefusalReason::Version,
                source.path.clone(),
                format!(
                    "{} states version {}, not the release version {}; Cargo and npm/Bun packages ship one version.",
                    source.path, source.version, manifest.version
                ),
            ));
        }
    }
    for file in &manifest.files {
        if file.version != manifest.version {
            return Err(refuse(
                RefusalReason::Version,
                file.path.clone(),
                format!(
                    "{} names release {}, not {}.",
                    file.path, file.version, manifest.version
                ),
            ));
        }
        if file.protocol_major != manifest.protocol_major {
            return Err(refuse(
                RefusalReason::ProtocolMajor,
                file.path.clone(),
                format!(
                    "{} names protocol major {}, not {}.",
                    file.path, file.protocol_major, manifest.protocol_major
                ),
            ));
        }
    }
    Ok(())
}

/// The SBOM's lockfile digests must be the manifest's pins.
fn check_lockfiles(dir: &Path, manifest: &ReleaseManifest) -> Result<(), ReleaseRefusal> {
    let pinned: Vec<&str> = manifest.lockfiles.iter().map(|p| p.path.as_str()).collect();
    if pinned != LOCKFILES {
        return Err(refuse(
            RefusalReason::Lockfile,
            LOCKFILES.join(", "),
            "The manifest does not pin exactly Cargo.lock and bun.lock; regenerate it with arcctl release manifest.",
        ));
    }
    let sbom: Option<Sbom> = scan::read_bounded(&dir.join(SBOM), MAX_METADATA_BYTES)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let Some(sbom) = sbom.filter(|s| s.kind == SBOM_KIND && s.format_version == FORMAT_VERSION)
    else {
        return Err(refuse(
            RefusalReason::Completeness,
            SBOM,
            "SBOM.json is not an ARC SBOM; regenerate the release with arcctl release manifest.",
        ));
    };
    for pin in &manifest.lockfiles {
        let found = sbom.lockfiles.iter().find(|p| p.path == pin.path);
        if found.map(|p| p.sha256.as_str()) != Some(pin.sha256.as_str()) {
            return Err(refuse(
                RefusalReason::Lockfile,
                pin.path.clone(),
                format!(
                    "{} drifted: the SBOM was generated from a {} that differs from the one the manifest pins.",
                    pin.path, pin.path
                ),
            ));
        }
    }
    Ok(())
}

/// Verify the release directory `dir` against `manifest`; with
/// `trusted_key`, the detached signature `<manifest>.sig` must verify
/// against a key pinned there. Nothing is written.
pub(crate) fn verify_release(
    dir: &Path,
    manifest: &Path,
    trusted_key: Option<&Path>,
) -> Result<VerifiedRelease, ReleaseRefusal> {
    let shown = manifest.display().to_string();
    let bytes = scan::read_bounded(manifest, MAX_METADATA_BYTES).map_err(|error| {
        refuse(
            RefusalReason::Missing,
            shown.clone(),
            format!("The release manifest {shown} cannot be read ({error}); pass the file arcctl release manifest wrote."),
        )
    })?;
    let key_id = match trusted_key {
        Some(key_file) => Some(check_signature(dir, manifest, &bytes, key_file)?),
        None => None,
    };
    let parsed: ReleaseManifest = serde_json::from_slice(&bytes)
        .ok()
        .filter(|m: &ReleaseManifest| m.kind == MANIFEST_KIND && m.format_version == FORMAT_VERSION)
        .ok_or_else(|| {
            refuse(
                RefusalReason::Changed,
                shown.clone(),
                format!("{shown} is not a format_version 1 ARC release manifest."),
            )
        })?;
    check_versions(&parsed, &shown)?;
    disclosure::check(&parsed)?;
    let on_disk = scan::files(dir, &[manifest, &signature_path(manifest)])?;
    completeness(on_disk.keys().map(String::as_str))?;
    completeness(parsed.files.iter().map(|f| f.path.as_str()))?;
    let mut listed = BTreeSet::new();
    for file in &parsed.files {
        if !listed.insert(file.path.as_str()) {
            return Err(refuse(
                RefusalReason::Changed,
                file.path.clone(),
                format!("{} is listed twice in the manifest.", file.path),
            ));
        }
        if !on_disk.contains_key(&file.path) {
            return Err(refuse(
                RefusalReason::Missing,
                file.path.clone(),
                format!(
                    "{} is listed in the manifest but missing from the release.",
                    file.path
                ),
            ));
        }
    }
    if let Some(extra) = on_disk.keys().find(|path| !listed.contains(path.as_str())) {
        return Err(refuse(
            RefusalReason::Extra,
            extra.clone(),
            format!("{extra} is in the release but not in the manifest; remove it or regenerate the manifest."),
        ));
    }
    check_lockfiles(dir, &parsed)?;
    for file in &parsed.files {
        let changed = |why: String| refuse(RefusalReason::Changed, file.path.clone(), why);
        if on_disk[&file.path].size != file.size {
            return Err(changed(format!(
                "{} is {} bytes, but the manifest records {}.",
                file.path, on_disk[&file.path].size, file.size
            )));
        }
        let digest = scan::digest(&dir.join(&file.path))
            .map_err(|error| changed(format!("{} cannot be read ({error}).", file.path)))?;
        if digest != file.sha256 {
            return Err(changed(format!(
                "{} does not match the SHA-256 digest the manifest records.",
                file.path
            )));
        }
    }
    Ok(VerifiedRelease {
        version: parsed.version,
        protocol_major: parsed.protocol_major,
        files: parsed.files.len(),
        key_id,
    })
}
