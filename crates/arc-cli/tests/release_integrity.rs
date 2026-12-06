//! Phase 5 Lane B target: `arcctl release manifest|verify` (NFR-024; SRS
//! L2448, §20.1 L2531-L2541, §20.5 L2583-L2590) and the install routes
//! (G-10, R-017). Contract: `.arc-verify/phase-5-install-release/contract.md`;
//! item numbers are the closing lists in `docs/requirements/closing.md`.
//! Signatures use a test Ed25519 key generated in the fixture only; nothing
//! is signed with a real identity, published or sent off the host.
//!
//! Every built binary gets a cleared environment, a temporary HOME, an
//! explicit PATH and explicit socket and database paths, and
//! LLVM_PROFILE_FILE through the shared instrumentation helper
//! (`fixtures/policy_daemon.rs`). The fixture directory is removed on drop.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "release_integrity/disclosure_cases.rs"]
mod disclosure_cases;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "release_integrity/manifest_cases.rs"]
mod manifest_cases;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "release_integrity/routes.rs"]
mod routes;
#[path = "release_integrity/support.rs"]
mod support;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use policy_daemon::{Mode, PolicyDaemon};
use sha2::{Digest, Sha256};
use std::fs;

/// Seam: the frozen `release` surface is registered in the built `arcctl`,
/// and the existing VND-016 per-file SHA-256 manifest the release manifest
/// reuses describes every packaged file exactly (`plugins package
/// --with-manifest`, offline, no daemon).
#[test]
fn seam_release_surface_is_registered_and_the_vnd016_manifest_matches_its_files() {
    let rig = PolicyDaemon::prepare(Mode::Production);
    let help = |args: &[&str]| {
        let mut all = args.to_vec();
        all.push("--help");
        let output = rig.arcctl(&all);
        assert!(output.status.success(), "{all:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(help(&[]).contains("\n  release "));
    let release = help(&["release"]);
    for subcommand in ["manifest", "verify"] {
        assert!(release.contains(&format!("\n  {subcommand} ")), "{release}");
    }
    assert!(help(&["release", "manifest"]).contains("--out <FILE>"));
    let verify = help(&["release", "verify"]);
    assert!(verify.contains("--manifest <FILE>"), "{verify}");
    assert!(verify.contains("--trusted-key <FILE>"), "{verify}");

    let package = rig.fixture.root.join("package");
    let out = package.to_str().unwrap();
    let output = rig.arcctl(&[
        "plugins",
        "package",
        "claude-code",
        "--out",
        out,
        "--with-manifest",
    ]);
    assert!(output.status.success(), "{output:?}");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(format!("{out}.arc-manifest.json")).unwrap()).unwrap();
    let files = manifest["files"].as_array().unwrap();
    assert!(!files.is_empty(), "{manifest}");
    for entry in files {
        let bytes = fs::read(package.join(entry["path"].as_str().unwrap())).unwrap();
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(entry["sha256"].as_str(), Some(digest.as_str()), "{entry}");
    }
}
