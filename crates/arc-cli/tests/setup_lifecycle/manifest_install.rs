//! NFR-024 item 11 success path and the composed `arcctl status --json`
//! (Phase 5 integration). A complete release is built in the fixture root
//! with the built `arcctl` only: `bin/arcctl` and `bin/arc-daemon`, desktop
//! bundle files, every adapter `arcctl plugins package` generates and the
//! root documents, then `arcctl release manifest --source` over a fixture
//! source workspace, signed with a test Ed25519 key. `arcctl setup install
//! --manifest --trusted-key` verifies it through the frozen
//! `verify_release` before the notice and installs; `arcctl status --json`
//! against a real daemon then carries the protocol, Lane A's
//! `least_privilege` section and Lane C's `resource_control` section, and
//! `arcctl setup uninstall --yes` restores HOME byte for byte. Nothing reads
//! the account; the launchctl stub records argv.
use crate::{
    coordination,
    policy_daemon::{Mode, PolicyDaemon},
    rig::{domain, snapshot, stderr, stdout, Rig},
    sweep_daemon,
};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};
use std::{fmt::Write as _, fs, path::Path};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const KEY_ID: &str = "arc-setup-release-test";
const SEED: [u8; 32] = [7; 32];
/// The vendors with an adapter package (`plugins package`).
const PACKAGED: [&str; 7] = [
    "claude-code",
    "codex",
    "antigravity",
    "qwen-code",
    "deepseek-harness",
    "pi",
    "opencode",
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn put(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Build the complete release under `<root>/release` and its source
/// workspace under `<root>/source`; return the signed manifest path inside
/// the release and the pinned trusted-key file outside it.
fn signed_release(rig: &Rig) -> (String, String) {
    let root = rig.root();
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("release");
    put(
        &dir.join("bin/arcctl"),
        fs::read(env!("CARGO_BIN_EXE_arcctl")).unwrap(),
    );
    put(
        &dir.join("bin/arc-daemon"),
        fs::read(sweep_daemon::daemon_binary()).unwrap(),
    );
    put(
        &dir.join("desktop/ARC.app/Contents/Info.plist"),
        "<plist version=\"1.0\"/>\n",
    );
    put(
        &dir.join("desktop/ARC.app/Contents/MacOS/arc-desktop"),
        [0xcf, 0xfa, 0xed, 0xfe],
    );
    put(&dir.join("LICENSE"), "Fixture license text.\n");
    put(&dir.join("CHANGELOG.md"), format!("# {VERSION}\n"));
    put(
        &dir.join("INSTALL.md"),
        fs::read(repository.join("docs/install.md")).unwrap(),
    );
    put(&dir.join("COMPATIBILITY.md"), "| OS | Vendor |\n");
    for vendor in PACKAGED {
        let out = dir.join("adapters").join(vendor);
        let output = rig.arcctl(&["plugins", "package", vendor, "--out", out.to_str().unwrap()]);
        assert!(output.status.success(), "{vendor}: {output:?}");
    }
    let source = root.join("source");
    put(
        &source.join("Cargo.toml"),
        format!("[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"{VERSION}\"\n"),
    );
    for manifest in [
        "apps/desktop/package.json",
        "packages/plugin-sdk/package.json",
    ] {
        put(
            &source.join(manifest),
            format!("{{\n  \"name\": \"fixture\",\n  \"version\": \"{VERSION}\"\n}}\n"),
        );
    }
    for lockfile in ["Cargo.lock", "bun.lock"] {
        put(
            &source.join(lockfile),
            fs::read(repository.join(lockfile)).unwrap(),
        );
    }
    let manifest = dir.join("release.manifest.json");
    let written = rig.arcctl(&[
        "release",
        "manifest",
        dir.to_str().unwrap(),
        "--out",
        manifest.to_str().unwrap(),
        "--source",
        source.to_str().unwrap(),
    ]);
    assert!(written.status.success(), "{written:?}");
    let key = SigningKey::from_bytes(&SEED);
    let signature = key.sign(&fs::read(&manifest).unwrap());
    put(
        Path::new(&format!("{}.sig", manifest.display())),
        json!({"format_version": 1, "algorithm": "ed25519", "key_id": KEY_ID,
            "signature": hex(&signature.to_bytes())})
        .to_string(),
    );
    let keys = root.join("trusted-keys.json");
    put(
        &keys,
        json!({"format_version": 1, "keys": [{"key_id": KEY_ID, "algorithm": "ed25519",
            "public_key": hex(key.verifying_key().as_bytes())}]})
        .to_string(),
    );
    (manifest.display().to_string(), keys.display().to_string())
}

/// NFR-024 item 11 (success path), DEC-023 item 5 and the composed status:
/// a complete, signed release verifies before the notice, the install
/// proceeds in full mode, `arcctl status --json` composes protocol,
/// `least_privilege` and `resource_control`, and uninstall restores HOME.
#[test]
fn nfr_024_setup_install_verifies_a_complete_signed_release_then_installs() {
    let _serial = coordination::serial();
    let rig = Rig::new(PolicyDaemon::prepare(Mode::Production));
    let (manifest, keys) = signed_release(&rig);
    let before = snapshot(rig.home());

    let install = rig.arcctl(&[
        "setup",
        "install",
        "--yes",
        "--manifest",
        &manifest,
        "--trusted-key",
        &keys,
    ]);
    assert!(install.status.success(), "{install:?}");
    let text = stdout(&install);
    let verified = text
        .find(&format!(
            "Release verified: version {VERSION}, protocol major "
        ))
        .unwrap_or_else(|| panic!("{text}"));
    let notice = text
        .find("ARC setup notice.")
        .unwrap_or_else(|| panic!("{text}"));
    assert!(
        verified < notice,
        "verification precedes the notice: {text}"
    );
    assert!(text.contains("Installed ARC (full mode)."), "{text}");
    assert!(rig.plist().is_file());
    assert!(rig.prefix().join("arcctl").is_file());
    assert_eq!(
        rig.launchctl_calls(),
        [format!("bootstrap {} {}", domain(), rig.plist().display())]
    );

    // A changed release byte is refused with the same trusted key.
    let tampered = rig.root().join("release/CHANGELOG.md");
    fs::write(&tampered, "# tampered\n").unwrap();
    let refused = rig.arcctl(&[
        "setup",
        "install",
        "--yes",
        "--manifest",
        &manifest,
        "--trusted-key",
        &keys,
    ]);
    assert!(!refused.status.success(), "{refused:?}");
    assert!(
        stderr(&refused).starts_with("SETUP_RELEASE_REFUSED\n"),
        "{refused:?}"
    );
    assert!(stderr(&refused).contains("CHANGELOG.md"), "{refused:?}");

    let rig = Rig {
        daemon: rig.daemon.start(),
        log: rig.log,
    };
    let status = rig.arcctl(&["status", "--json"]);
    assert!(status.status.success(), "{status:?}");
    let report: Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(report["schema_version"], 1, "{report}");
    assert_eq!(report["daemon"], "running", "{report}");
    assert_eq!(
        report["protocol_version"],
        arc_ipc::PROTOCOL_VERSION,
        "{report}"
    );
    assert_eq!(report["least_privilege"]["mode"], "full", "{report}");
    assert_eq!(report["least_privilege"]["reduced"], json!([]), "{report}");
    let controls = &report["resource_control"]["resource_control"];
    assert!(controls.is_object(), "{report}");
    if cfg!(target_os = "macos") {
        assert_eq!(controls["hard_ram_limit"], "unsupported", "{report}");
        assert_eq!(
            controls["admission_priority_control"], "supported",
            "{report}"
        );
    }

    let uninstall = rig.arcctl(&["setup", "uninstall", "--yes"]);
    assert!(uninstall.status.success(), "{uninstall:?}");
    assert!(!rig.plist().exists());
    assert!(!rig.prefix().exists());
    assert_eq!(snapshot(rig.home()), before);
}
