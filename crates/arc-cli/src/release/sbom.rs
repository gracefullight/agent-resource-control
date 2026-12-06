//! The SBOM and version sources of a release, read from the source
//! workspace with no new dependency (SRS L2539, L2586, L2590):
//! `Cargo.lock` `[[package]]` tables and the `bun.lock` `packages` map give
//! the components; the lockfile digests are pinned; `Cargo.toml`
//! `[workspace.package] version` must equal every released `package.json`
//! version.
use super::{
    model::{
        refuse, Component, Pin, Sbom, VersionSource, CARGO_MANIFEST, FORMAT_VERSION, LOCKFILES,
        PACKAGE_JSONS, SBOM_KIND,
    },
    verify_api::{RefusalReason, ReleaseRefusal},
};
use std::{fs, path::Path};

/// The source workspace's lockfiles, version sources and SBOM.
#[derive(Debug)]
pub(crate) struct SourceFacts {
    pub(crate) version: String,
    pub(crate) version_sources: Vec<VersionSource>,
    pub(crate) lockfiles: Vec<Pin>,
    pub(crate) sbom: Sbom,
}

fn read_text(
    source: &Path,
    relative: &str,
    reason: RefusalReason,
) -> Result<String, ReleaseRefusal> {
    fs::read_to_string(source.join(relative)).map_err(|error| {
        refuse(
            reason,
            relative,
            format!(
                "{relative} cannot be read under the source workspace {} ({error}); run from the ARC repository root or pass --source <dir>.",
                source.display()
            ),
        )
    })
}

/// The quoted value of `key = "value"` on a TOML line.
fn toml_string<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line
        .trim()
        .strip_prefix(key)?
        .trim_start()
        .strip_prefix('=')?;
    rest.trim().strip_prefix('"')?.strip_suffix('"')
}

/// `[workspace.package] version` of `Cargo.toml`.
pub(crate) fn cargo_workspace_version(text: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            inside = trimmed == "[workspace.package]";
        } else if inside {
            if let Some(version) = toml_string(trimmed, "version") {
                return Some(version.to_owned());
            }
        }
    }
    None
}

/// Every `[[package]]` of `Cargo.lock`.
pub(crate) fn cargo_components(text: &str) -> Vec<Component> {
    let mut components = Vec::new();
    let mut current: Option<Component> = None;
    for line in text.lines().chain(std::iter::once("[[end]]")) {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            components.extend(current.take().filter(|c| !c.name.is_empty()));
            if trimmed == "[[package]]" {
                current = Some(Component {
                    ecosystem: "cargo".into(),
                    name: String::new(),
                    version: String::new(),
                    source: "workspace".into(),
                });
            }
        } else if let Some(component) = current.as_mut() {
            if let Some(value) = toml_string(trimmed, "name") {
                component.name = value.into();
            } else if let Some(value) = toml_string(trimmed, "version") {
                component.version = value.into();
            } else if let Some(value) = toml_string(trimmed, "source") {
                component.source = value.into();
            }
        }
    }
    components
}

/// Every entry of the `bun.lock` `packages` map: `"key": ["name@version", ...`.
pub(crate) fn bun_components(text: &str) -> Vec<Component> {
    let mut components = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line == "  \"packages\": {" {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if line.starts_with("  }") {
            break;
        }
        let Some((_, spec)) = line.trim().split_once(": [\"") else {
            continue;
        };
        let Some(spec) = spec.split('"').next() else {
            continue;
        };
        // `@scope/name@1.2.3` or `name@workspace:apps/desktop`.
        let Some(at) = spec.get(1..).and_then(|rest| rest.find('@')).map(|i| i + 1) else {
            continue;
        };
        let (name, version) = (&spec[..at], &spec[at + 1..]);
        let (version, source) = match version.split_once(':') {
            Some((kind, place)) => (place.to_owned(), kind.to_owned()),
            None => (version.to_owned(), "npm".to_owned()),
        };
        components.push(Component {
            ecosystem: "npm".into(),
            name: name.into(),
            version,
            source,
        });
    }
    components
}

/// Read `source` and check the release version: `Cargo.toml` must state
/// this arcctl's version and every released `package.json` the same one.
pub(crate) fn source_facts(
    source: &Path,
    own_version: &str,
) -> Result<SourceFacts, ReleaseRefusal> {
    let cargo = read_text(source, CARGO_MANIFEST, RefusalReason::Version)?;
    let version = cargo_workspace_version(&cargo).ok_or_else(|| {
        refuse(
            RefusalReason::Version,
            CARGO_MANIFEST,
            "Cargo.toml has no [workspace.package] version; set it to the release version.",
        )
    })?;
    if version != own_version {
        return Err(refuse(
            RefusalReason::Version,
            CARGO_MANIFEST,
            format!("Cargo.toml states version {version}, but this arcctl is {own_version}; build the release with the arcctl of the same version."),
        ));
    }
    let mut version_sources = vec![VersionSource {
        path: CARGO_MANIFEST.into(),
        version: version.clone(),
    }];
    for relative in PACKAGE_JSONS {
        let text = read_text(source, relative, RefusalReason::Version)?;
        let stated = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|value| value.get("version")?.as_str().map(str::to_owned));
        let Some(stated) = stated.filter(|stated| *stated == version) else {
            return Err(refuse(
                RefusalReason::Version,
                relative,
                format!("{relative} does not state version {version} from Cargo.toml; npm/Bun packages and Cargo crates ship one release version (set \"version\": \"{version}\")."),
            ));
        };
        version_sources.push(VersionSource {
            path: relative.into(),
            version: stated,
        });
    }
    let mut lockfiles = Vec::new();
    let mut components = Vec::new();
    for relative in LOCKFILES {
        let text = read_text(source, relative, RefusalReason::Lockfile)?;
        lockfiles.push(Pin {
            path: relative.into(),
            sha256: crate::plugins::release_seam::sha256(text.as_bytes()),
        });
        let found = if relative == "Cargo.lock" {
            cargo_components(&text)
        } else {
            bun_components(&text)
        };
        if found.is_empty() {
            return Err(refuse(
                RefusalReason::Lockfile,
                relative,
                format!("{relative} lists no component; regenerate it with the package manager."),
            ));
        }
        components.extend(found);
    }
    components.sort();
    components.dedup();
    let sbom = Sbom {
        format_version: FORMAT_VERSION,
        kind: SBOM_KIND.into(),
        release_version: version.clone(),
        lockfiles: lockfiles.clone(),
        components,
    };
    Ok(SourceFacts {
        version,
        version_sources,
        lockfiles,
        sbom,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lockfile_parsers_read_cargo_tables_and_bun_package_specs() {
        let cargo = "version = 4\n\n[[package]]\nname = \"arc-cli\"\nversion = \"0.1.0\"\ndependencies = [\n \"serde\",\n]\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
        let found = cargo_components(cargo);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].name.as_str(), found[0].source.as_str()),
            ("arc-cli", "workspace")
        );
        assert_eq!(found[1].version, "1.0.0");
        let bun = "{\n  \"packages\": {\n    \"@arc/desktop\": [\"@arc/desktop@workspace:apps/desktop\"],\n\n    \"@babel/core\": [\"@babel/core@7.29.7\", \"\", {}, \"sha512-x\"],\n\n    \"clsx\": [\"clsx@2.1.1\", \"\", {}, \"sha512-y\"],\n  }\n}\n";
        let found = bun_components(bun);
        let names: Vec<_> = found
            .iter()
            .map(|c| (c.name.as_str(), c.version.as_str(), c.source.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("@arc/desktop", "apps/desktop", "workspace"),
                ("@babel/core", "7.29.7", "npm"),
                ("clsx", "2.1.1", "npm"),
            ]
        );
        assert_eq!(
            cargo_workspace_version(
                "[workspace]\nversion = \"9\"\n[workspace.package]\nversion = \"0.1.0\"\n"
            ),
            Some("0.1.0".into())
        );
    }
}
