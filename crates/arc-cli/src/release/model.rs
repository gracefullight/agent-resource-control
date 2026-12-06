//! The ARC release manifest and SBOM (NFR-024; SRS §20.1 L2531-L2541,
//! §20.5 L2583-L2590). The manifest is the release's own type: the VND-016
//! per-file SHA-256 (`arc_ipc::plugins::package_update::ManifestFile`) plus
//! the size, the release version and the protocol major of every file, the
//! pinned lockfile digests and the version sources. The package manifest is
//! unchanged.
use super::verify_api::{RefusalReason, ReleaseRefusal};
use arc_ipc::plugins::VendorId;
use serde::{Deserialize, Serialize};

pub(crate) const FORMAT_VERSION: u32 = 1;
pub(crate) const MANIFEST_KIND: &str = "arc-release-manifest";
pub(crate) const SBOM_KIND: &str = "arc-sbom";
/// The detached Ed25519 signature beside the manifest: `<manifest>.sig`.
pub(crate) const SIGNATURE_SUFFIX: &str = ".sig";
/// The SBOM `arcctl release manifest` writes into the release directory.
pub(crate) const SBOM: &str = "SBOM.json";
/// The release-directory completeness gate (SRS L2539-L2540): license,
/// changelog, SBOM, install/uninstall guide and compatibility matrix.
pub(crate) const REQUIRED: [&str; 5] = [
    "LICENSE",
    "CHANGELOG.md",
    SBOM,
    "INSTALL.md",
    "COMPATIBILITY.md",
];
/// The lockfiles the SBOM is generated from and the manifest pins (L2586).
pub(crate) const LOCKFILES: [&str; 2] = ["Cargo.lock", "bun.lock"];
/// The workspace manifest whose `[workspace.package] version` is the
/// release version.
pub(crate) const CARGO_MANIFEST: &str = "Cargo.toml";
/// The npm/Bun packages released with the same version (L2590).
pub(crate) const PACKAGE_JSONS: [&str; 2] = [
    "apps/desktop/package.json",
    "packages/plugin-sdk/package.json",
];
/// The vendors `arcctl plugins package` generates a package for (L2537);
/// a release carries each under `adapters/<vendor>/`. The other four
/// vendors are hook-only (`arcctl hooks install`).
pub(crate) const PACKAGED_VENDORS: [VendorId; 7] = [
    VendorId::ClaudeCode,
    VendorId::Codex,
    VendorId::Antigravity,
    VendorId::QwenCode,
    VendorId::DeepseekHarness,
    VendorId::Pi,
    VendorId::Opencode,
];
/// The largest manifest or SBOM `arcctl release verify` reads.
pub(crate) const MAX_METADATA_BYTES: u64 = 16 * 1024 * 1024;

/// What a release file is, from its directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ArtifactKind {
    /// `bin/`: `arcctl`, `arc-daemon`.
    Binary,
    /// `desktop/`: the desktop bundle files.
    DesktopBundle,
    /// `adapters/<vendor>/`: a generated adapter package.
    AdapterPackage,
    /// Everything else: license, changelog, SBOM, guides.
    Document,
}

impl ArtifactKind {
    pub(crate) fn of(path: &str) -> Self {
        match path.split('/').next() {
            Some("bin") if path.contains('/') => Self::Binary,
            Some("desktop") if path.contains('/') => Self::DesktopBundle,
            Some("adapters") if path.contains('/') => Self::AdapterPackage,
            _ => Self::Document,
        }
    }
}

/// One release file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReleaseFile {
    /// Relative to the release directory, `/`-separated.
    pub(crate) path: String,
    pub(crate) kind: ArtifactKind,
    pub(crate) sha256: String,
    pub(crate) size: u64,
    pub(crate) version: String,
    pub(crate) protocol_major: u32,
}

/// A file and the SHA-256 of its bytes (lockfile pins).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pin {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

/// A file that states the release version, and the version it states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VersionSource {
    pub(crate) path: String,
    pub(crate) version: String,
}

/// One adapter's permission disclosure (NFR-024 item 10, SRS L2588), from
/// the registered format its `arcctl plugins install` notice prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PermissionDisclosure {
    /// The hook the vendor runs on each tool call; `None`: no hook.
    pub(crate) hooks: Option<String>,
    /// What that hook or package can see.
    pub(crate) can_see: String,
    /// What it can change, rewrite or block.
    pub(crate) can_change: String,
    /// Where a user-scope install writes, `~/`-relative, with each role.
    pub(crate) writes: Vec<String>,
}

/// One adapter package in the release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AdapterPackage {
    pub(crate) vendor: VendorId,
    pub(crate) path: String,
    pub(crate) files: usize,
    /// Absent only in a manifest arcctl did not write; verify refuses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) permissions: Option<PermissionDisclosure>,
}

/// `arcctl release manifest --out <file>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReleaseManifest {
    pub(crate) format_version: u32,
    pub(crate) kind: String,
    pub(crate) version: String,
    pub(crate) protocol_major: u32,
    pub(crate) version_sources: Vec<VersionSource>,
    pub(crate) lockfiles: Vec<Pin>,
    pub(crate) adapters: Vec<AdapterPackage>,
    pub(crate) files: Vec<ReleaseFile>,
}

/// One SBOM component.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Component {
    /// `cargo` or `npm`.
    pub(crate) ecosystem: String,
    pub(crate) name: String,
    pub(crate) version: String,
    /// The lockfile's source: a registry URL, `workspace`, git or path.
    pub(crate) source: String,
}

/// `SBOM.json`: every locked component and the lockfiles it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Sbom {
    pub(crate) format_version: u32,
    pub(crate) kind: String,
    pub(crate) release_version: String,
    pub(crate) lockfiles: Vec<Pin>,
    pub(crate) components: Vec<Component>,
}

/// A refusal naming `path`.
pub(crate) fn refuse(
    reason: RefusalReason,
    path: impl Into<String>,
    detail: impl Into<String>,
) -> ReleaseRefusal {
    ReleaseRefusal {
        reason,
        path: path.into(),
        detail: detail.into(),
    }
}

/// The release version this `arcctl` belongs to: the workspace version.
pub(crate) const fn own_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_kinds_follow_the_release_layout() {
        assert_eq!(ArtifactKind::of("bin/arcctl"), ArtifactKind::Binary);
        assert_eq!(
            ArtifactKind::of("desktop/ARC.app/Contents/Info.plist"),
            ArtifactKind::DesktopBundle
        );
        assert_eq!(
            ArtifactKind::of("adapters/pi/package.json"),
            ArtifactKind::AdapterPackage
        );
        for document in ["LICENSE", "bin", "SBOM.json", "docs/x.md"] {
            assert_eq!(ArtifactKind::of(document), ArtifactKind::Document);
        }
    }
}
