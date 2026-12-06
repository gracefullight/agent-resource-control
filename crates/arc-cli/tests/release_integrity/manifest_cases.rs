//! NFR-024 items 1-11 (closing.md "Phase 5 stable release"): the release
//! manifest round trip and every refusal of `arcctl release manifest` and
//! `arcctl release verify`, through the built `arcctl`.
use crate::support::{
    passed, refused, repository, sha256, tree, Release, KEY_ID, PACKAGED, VERSION,
};
use std::{fs, path::Path};

const VERIFY: &str = "RELEASE_VERIFY_REFUSED";
const MANIFEST: &str = "RELEASE_MANIFEST_REFUSED";

/// NFR-024 items 1, 3, 5-10: the manifest lists every release file
/// (binaries, desktop bundle files, adapter packages, documents) with its
/// SHA-256, size, version and protocol major; the SBOM is generated from
/// `Cargo.lock` and `bun.lock` whose digests the manifest pins; the version
/// sources are one version; every packaged adapter is present. The release
/// then verifies unsigned and, signed with the test key, against the pinned
/// key; a manifest and signature kept inside the release are ignored.
#[test]
fn release_manifest_round_trip_lists_every_artifact_and_verifies_signed() {
    let release = Release::new();
    let stdout = passed(&release.write_manifest());
    assert!(stdout.contains("7 adapter packages"), "{stdout}");
    let manifest = release.manifest_json();
    assert_eq!(manifest["kind"], "arc-release-manifest");
    assert_eq!(manifest["version"], VERSION);
    assert_eq!(manifest["protocol_major"], arc_ipc::PROTOCOL_VERSION);
    let on_disk = tree(&release.dir);
    let files = manifest["files"].as_array().unwrap();
    let listed: Vec<&str> = files.iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(
        listed,
        on_disk.keys().map(String::as_str).collect::<Vec<_>>()
    );
    for file in files {
        let path = file["path"].as_str().unwrap();
        let bytes = &on_disk[path];
        assert_eq!(file["sha256"], sha256(bytes), "{path}");
        assert_eq!(file["size"], bytes.len(), "{path}");
        assert_eq!(file["version"], VERSION, "{path}");
        assert_eq!(file["protocol_major"], arc_ipc::PROTOCOL_VERSION, "{path}");
        let kind = match path.split('/').next().unwrap() {
            "bin" => "binary",
            "desktop" => "desktop_bundle",
            "adapters" => "adapter_package",
            _ => "document",
        };
        assert_eq!(file["kind"], kind, "{path}");
    }
    for required in [
        "bin/arcctl",
        "bin/arc-daemon",
        "desktop/ARC.app/Contents/Info.plist",
        "LICENSE",
        "CHANGELOG.md",
        "SBOM.json",
        "INSTALL.md",
        "COMPATIBILITY.md",
    ] {
        assert!(listed.contains(&required), "{required}");
    }
    let adapters = manifest["adapters"].as_array().unwrap();
    assert_eq!(adapters.len(), PACKAGED.len());
    for (entry, vendor) in adapters.iter().zip(PACKAGED) {
        assert_eq!(entry["vendor"], vendor);
        assert!(entry["files"].as_u64().unwrap() > 0, "{entry}");
    }
    let sources: Vec<_> = manifest["version_sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["path"].as_str().unwrap(), s["version"].as_str().unwrap()))
        .collect();
    assert_eq!(
        sources,
        [
            ("Cargo.toml", VERSION),
            ("apps/desktop/package.json", VERSION),
            ("packages/plugin-sdk/package.json", VERSION)
        ]
    );
    let sbom: serde_json::Value = serde_json::from_slice(&on_disk["SBOM.json"]).unwrap();
    for (index, lockfile) in ["Cargo.lock", "bun.lock"].into_iter().enumerate() {
        let digest = sha256(&fs::read(repository().join(lockfile)).unwrap());
        assert_eq!(manifest["lockfiles"][index]["path"], lockfile);
        assert_eq!(manifest["lockfiles"][index]["sha256"], digest);
        assert_eq!(sbom["lockfiles"][index]["sha256"], digest);
    }
    let components = sbom["components"].as_array().unwrap();
    let has = |ecosystem: &str, name: &str| {
        components
            .iter()
            .any(|c| c["ecosystem"] == ecosystem && c["name"] == name)
    };
    assert!(
        has("cargo", "arc-cli") && has("cargo", "ed25519-dalek"),
        "{sbom}"
    );
    assert!(
        has("npm", "react") && has("npm", "@tauri-apps/api"),
        "{sbom}"
    );

    assert!(passed(&release.verify(None)).contains("unsigned check"));
    release.sign();
    let signed = passed(&release.verify(Some(&release.keys)));
    assert!(
        signed.contains(&format!("signed by the pinned key {KEY_ID}")),
        "{signed}"
    );
    assert!(
        signed.contains(&format!("{} files match", files.len())),
        "{signed}"
    );

    // A manifest and its signature written inside the release are ignored.
    let inside = Release {
        manifest: release.dir.join("release.manifest.json"),
        ..release
    };
    passed(&inside.write_manifest());
    inside.sign();
    passed(&inside.verify(Some(&inside.keys)));
}

/// A reversible change to the release: apply, then undo.
struct Case {
    reason: &'static str,
    path: String,
    keyed: bool,
    apply: Box<dyn Fn(&Release)>,
}

fn edit_manifest(release: &Release, change: impl Fn(&mut serde_json::Value)) {
    let mut manifest = release.manifest_json();
    change(&mut manifest);
    fs::write(
        &release.manifest,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

fn entry<'a>(manifest: &'a mut serde_json::Value, path: &str) -> &'a mut serde_json::Value {
    manifest["files"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["path"] == path)
        .unwrap()
}

fn flip_byte(path: &Path) {
    let mut bytes = fs::read(path).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x01;
    fs::write(path, bytes).unwrap();
}

/// NFR-024 items 2-5, 7 and 8: `arcctl release verify` refuses a changed
/// byte, a missing and an extra file, a version and a protocol-major
/// mismatch, a bad, missing or unpinned signature with a supplied key, an
/// incomplete release, lockfile drift and a version source that is not the
/// release version. Each refusal names the offending path and exits
/// non-zero; undoing the change makes the release verify again.
#[test]
fn release_verify_refuses_each_case_naming_the_file_and_exiting_non_zero() {
    let release = Release::new();
    passed(&release.write_manifest());
    release.sign();
    passed(&release.verify(Some(&release.keys)));
    let pristine_dir = tree(&release.dir);
    let pristine_manifest = fs::read(&release.manifest).unwrap();
    let pristine_signature = fs::read(release.signature()).unwrap();
    let signature = release.signature().display().to_string();
    let keyed = |reason, path: &str, apply: Box<dyn Fn(&Release)>| Case {
        reason,
        path: path.into(),
        keyed: true,
        apply,
    };
    let plain = |reason, path: &str, apply: Box<dyn Fn(&Release)>| Case {
        reason,
        path: path.into(),
        keyed: false,
        apply,
    };
    let manifest_path = release.manifest.display().to_string();
    let cases = [
        keyed(
            "changed",
            "bin/arc-daemon",
            Box::new(|r| flip_byte(&r.dir.join("bin/arc-daemon"))),
        ),
        keyed(
            "changed",
            "adapters/pi/package.json",
            Box::new(|r| flip_byte(&r.dir.join("adapters/pi/package.json"))),
        ),
        keyed(
            "missing",
            "desktop/ARC.app/Contents/Info.plist",
            Box::new(|r| {
                fs::remove_file(r.dir.join("desktop/ARC.app/Contents/Info.plist")).unwrap()
            }),
        ),
        keyed(
            "extra",
            "bin/extra-tool",
            Box::new(|r| fs::write(r.dir.join("bin/extra-tool"), "#!/bin/sh\n").unwrap()),
        ),
        keyed(
            "completeness",
            "LICENSE",
            Box::new(|r| fs::remove_file(r.dir.join("LICENSE")).unwrap()),
        ),
        keyed(
            "completeness",
            "adapters/opencode",
            Box::new(|r| fs::remove_dir_all(r.dir.join("adapters/opencode")).unwrap()),
        ),
        keyed(
            "signature",
            &signature,
            Box::new(|r| {
                fs::write(
                    &r.manifest,
                    [fs::read(&r.manifest).unwrap(), b"\n".to_vec()].concat(),
                )
                .unwrap()
            }),
        ),
        keyed(
            "signature",
            &signature,
            Box::new(|r| fs::remove_file(r.signature()).unwrap()),
        ),
        keyed("signature", &signature, Box::new(|r| r.sign_with([7; 32]))),
        plain(
            "version",
            "bin/arcctl",
            Box::new(|r| edit_manifest(r, |m| entry(m, "bin/arcctl")["version"] = "9.9.9".into())),
        ),
        plain(
            "version",
            &manifest_path,
            Box::new(|r| edit_manifest(r, |m| m["version"] = "9.9.9".into())),
        ),
        plain(
            "protocol_major",
            "bin/arc-daemon",
            Box::new(|r| {
                edit_manifest(r, |m| {
                    entry(m, "bin/arc-daemon")["protocol_major"] = 2.into()
                })
            }),
        ),
        plain(
            "protocol_major",
            &manifest_path,
            Box::new(|r| edit_manifest(r, |m| m["protocol_major"] = 2.into())),
        ),
        plain(
            "version",
            "apps/desktop/package.json",
            Box::new(|r| edit_manifest(r, |m| m["version_sources"][1]["version"] = "0.0.9".into())),
        ),
        plain(
            "lockfile",
            "Cargo.lock",
            Box::new(|r| edit_manifest(r, |m| m["lockfiles"][0]["sha256"] = "0".repeat(64).into())),
        ),
        plain(
            "lockfile",
            "bun.lock",
            Box::new(|r| edit_manifest(r, |m| m["lockfiles"][1]["sha256"] = "f".repeat(64).into())),
        ),
    ];
    for case in &cases {
        (case.apply)(&release);
        let key = case.keyed.then_some(release.keys.as_path());
        refused(&release.verify(key), VERIFY, case.reason, &case.path);
        // Undo: the release, manifest and signature bytes as written.
        let now = tree(&release.dir);
        for path in now.keys().filter(|p| !pristine_dir.contains_key(*p)) {
            fs::remove_file(release.dir.join(path)).unwrap();
        }
        for (path, bytes) in &pristine_dir {
            if now.get(path) != Some(bytes) {
                let target = release.dir.join(path);
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::write(target, bytes).unwrap();
            }
        }
        fs::write(&release.manifest, &pristine_manifest).unwrap();
        fs::write(release.signature(), &pristine_signature).unwrap();
        passed(&release.verify(Some(&release.keys)));
    }
    // An unreadable key file is refused by name, before any file is read.
    let broken = release.rig.fixture.root.join("broken-keys.json");
    fs::write(&broken, "{").unwrap();
    refused(
        &release.verify(Some(&broken)),
        VERIFY,
        "signature",
        broken.to_str().unwrap(),
    );
}

/// NFR-024 items 5 and 8 at generation: `arcctl release manifest` refuses
/// a `package.json` or `Cargo.toml` version that is not the release version
/// and an incomplete release, naming the file, and writes neither the
/// manifest nor the SBOM.
#[test]
fn release_manifest_refuses_split_versions_and_incomplete_releases_writing_nothing() {
    let release = Release::new();
    let package = release.source.join("packages/plugin-sdk/package.json");
    let original = fs::read(&package).unwrap();
    fs::write(&package, "{\"version\": \"9.9.9\"}\n").unwrap();
    refused(
        &release.write_manifest(),
        MANIFEST,
        "version",
        "packages/plugin-sdk/package.json",
    );
    fs::write(&package, &original).unwrap();
    let cargo = release.source.join("Cargo.toml");
    let original = fs::read(&cargo).unwrap();
    fs::write(&cargo, "[workspace.package]\nversion = \"9.9.9\"\n").unwrap();
    refused(&release.write_manifest(), MANIFEST, "version", "Cargo.toml");
    fs::write(&cargo, &original).unwrap();
    fs::remove_file(release.dir.join("CHANGELOG.md")).unwrap();
    refused(
        &release.write_manifest(),
        MANIFEST,
        "completeness",
        "CHANGELOG.md",
    );
    assert!(!release.manifest.exists());
    assert!(!release.dir.join("SBOM.json").exists());
}
