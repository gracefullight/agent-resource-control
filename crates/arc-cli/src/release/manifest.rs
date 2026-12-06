//! `arcctl release manifest <dir> --out <file> [--source <workspace>]`:
//! write `SBOM.json` into the release directory from the source
//! workspace's `Cargo.lock` and `bun.lock`, then the checksum manifest of
//! every release file (binaries under `bin/`, desktop bundle files under
//! `desktop/`, adapter packages under `adapters/<vendor>/`, documents),
//! each with SHA-256, size, version and protocol major, the pinned lockfile
//! digests, the version sources and each adapter's permission disclosure
//! ([`disclosure`], NFR-024 item 10). The release must already be complete
//! (LICENSE, CHANGELOG.md, INSTALL.md, COMPATIBILITY.md, every packaged
//! adapter) and one version; nothing is signed here (a real signing
//! identity is EXTERNAL).
use super::{
    disclosure,
    model::{
        own_version, refuse, AdapterPackage, ArtifactKind, ReleaseFile, ReleaseManifest,
        FORMAT_VERSION, MANIFEST_KIND, SBOM, SIGNATURE_SUFFIX,
    },
    sbom, scan,
    verify_api::{completeness, RefusalReason, ReleaseRefusal},
};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

/// `<manifest>.sig`.
pub(crate) fn signature_path(manifest: &Path) -> PathBuf {
    let mut name = OsString::from(manifest.as_os_str());
    name.push(SIGNATURE_SUFFIX);
    PathBuf::from(name)
}

/// Build and write the manifest; the written manifest on success.
pub(crate) fn write(
    dir: &Path,
    out: &Path,
    source: &Path,
) -> Result<ReleaseManifest, ReleaseRefusal> {
    let facts = sbom::source_facts(source, own_version())?;
    let signature = signature_path(out);
    // Completeness before the SBOM write, so a refused run writes nothing.
    let mut listed: Vec<String> = scan::files(dir, &[out, &signature])?.into_keys().collect();
    if !listed.iter().any(|path| path == SBOM) {
        listed.push(SBOM.into());
    }
    completeness(listed.iter().map(String::as_str))?;
    let mut sbom_bytes = serde_json::to_vec_pretty(&facts.sbom).expect("SBOM serializes");
    sbom_bytes.push(b'\n');
    let written = |path: &Path, bytes: &[u8]| {
        fs::write(path, bytes).map_err(|error| {
            refuse(
                RefusalReason::Missing,
                path.display().to_string(),
                format!(
                    "Cannot write {} ({error}); check the directory's permissions.",
                    path.display()
                ),
            )
        })
    };
    written(&dir.join(SBOM), &sbom_bytes)?;
    let on_disk = scan::files(dir, &[out, &signature])?;
    let mut files = Vec::with_capacity(on_disk.len());
    for (path, found) in &on_disk {
        let sha256 = scan::digest(&dir.join(path)).map_err(|error| {
            refuse(
                RefusalReason::Missing,
                path.clone(),
                format!("{path} cannot be read ({error})."),
            )
        })?;
        files.push(ReleaseFile {
            path: path.clone(),
            kind: ArtifactKind::of(path),
            sha256,
            size: found.size,
            version: facts.version.clone(),
            protocol_major: arc_ipc::PROTOCOL_VERSION,
        });
    }
    let adapters = super::model::PACKAGED_VENDORS
        .iter()
        .map(|vendor| {
            let path = format!("adapters/{}", vendor.as_str());
            let prefix = format!("{path}/");
            Ok(AdapterPackage {
                vendor: *vendor,
                files: files.iter().filter(|f| f.path.starts_with(&prefix)).count(),
                path,
                permissions: Some(disclosure::of(*vendor)?),
            })
        })
        .collect::<Result<_, ReleaseRefusal>>()?;
    let manifest = ReleaseManifest {
        format_version: FORMAT_VERSION,
        kind: MANIFEST_KIND.into(),
        version: facts.version,
        protocol_major: arc_ipc::PROTOCOL_VERSION,
        version_sources: facts.version_sources,
        lockfiles: facts.lockfiles,
        adapters,
        files,
    };
    let mut bytes = serde_json::to_vec_pretty(&manifest).expect("manifest serializes");
    bytes.push(b'\n');
    written(out, &bytes)?;
    Ok(manifest)
}
