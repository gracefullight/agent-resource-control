//! A release directory, a source workspace and a test Ed25519 key for the
//! `arcctl release` tests, all inside the fixture directory (removed on
//! drop). The release holds the built `arcctl` and `arc-daemon` under
//! `bin/`, desktop bundle files under `desktop/`, every adapter package
//! `arcctl plugins package` generates under `adapters/<vendor>/` and the
//! root documents. The source workspace states the built version in
//! `Cargo.toml` and both released `package.json` files and carries the
//! repository's `Cargo.lock` and `bun.lock`. Nothing reads the account.
use crate::{
    policy_daemon::{Mode, PolicyDaemon},
    sweep_daemon,
};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Output,
};

/// The vendors whose packages a release carries.
pub const PACKAGED: [&str; 7] = [
    "claude-code",
    "codex",
    "antigravity",
    "qwen-code",
    "deepseek-harness",
    "pi",
    "opencode",
];
/// The 11 catalogue vendor ids, in catalogue order.
pub const VENDORS: [&str; 11] = [
    "claude-code",
    "codex",
    "cursor",
    "antigravity",
    "grok-build",
    "kiro",
    "qwen-code",
    "deepseek-harness",
    "pi",
    "command-code",
    "opencode",
];
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const KEY_ID: &str = "arc-release-test";
const SEED: [u8; 32] = [42; 32];

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Every regular file below `dir`, by `/`-separated relative path.
pub fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![(dir.to_path_buf(), String::new())];
    while let Some((path, relative)) = pending.pop() {
        for entry in fs::read_dir(&path).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            let child = if relative.is_empty() {
                name
            } else {
                format!("{relative}/{name}")
            };
            if entry.file_type().unwrap().is_dir() {
                pending.push((entry.path(), child));
            } else {
                files.insert(child, fs::read(entry.path()).unwrap());
            }
        }
    }
    files
}

pub struct Release {
    pub rig: PolicyDaemon,
    pub dir: PathBuf,
    pub source: PathBuf,
    pub manifest: PathBuf,
    pub keys: PathBuf,
}

impl Release {
    pub fn new() -> Self {
        let rig = PolicyDaemon::prepare(Mode::Production);
        let root = rig.fixture.root.clone();
        let dir = root.join("release");
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_arcctl"), bin.join("arcctl")).unwrap();
        fs::copy(sweep_daemon::daemon_binary(), bin.join("arc-daemon")).unwrap();
        let contents = dir.join("desktop/ARC.app/Contents");
        write(&contents.join("Info.plist"), "<plist version=\"1.0\"/>\n");
        write(
            &contents.join("MacOS/arc-desktop"),
            [0xcf, 0xfa, 0xed, 0xfe],
        );
        let guide = fs::read(repository().join("docs/install.md")).unwrap();
        for (name, bytes) in [
            ("LICENSE", b"Fixture license text.\n".to_vec()),
            ("CHANGELOG.md", format!("# {VERSION}\n").into_bytes()),
            ("INSTALL.md", guide),
            ("COMPATIBILITY.md", b"| OS | Vendor |\n".to_vec()),
        ] {
            write(&dir.join(name), bytes);
        }
        for vendor in PACKAGED {
            let out = dir.join("adapters").join(vendor);
            let output =
                rig.arcctl(&["plugins", "package", vendor, "--out", out.to_str().unwrap()]);
            assert!(output.status.success(), "{vendor}: {output:?}");
        }
        let source = root.join("source");
        write(
            &source.join("Cargo.toml"),
            format!("[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"{VERSION}\"\n"),
        );
        for manifest in [
            "apps/desktop/package.json",
            "packages/plugin-sdk/package.json",
        ] {
            write(
                &source.join(manifest),
                format!("{{\n  \"name\": \"fixture\",\n  \"version\": \"{VERSION}\"\n}}\n"),
            );
        }
        for lockfile in ["Cargo.lock", "bun.lock"] {
            fs::copy(repository().join(lockfile), source.join(lockfile)).unwrap();
        }
        let public = SigningKey::from_bytes(&SEED).verifying_key();
        let keys = root.join("trusted-keys.json");
        write(
            &keys,
            serde_json::json!({"format_version": 1, "keys": [{
                "key_id": KEY_ID, "algorithm": "ed25519", "public_key": hex(public.as_bytes()),
            }]})
            .to_string(),
        );
        Self {
            manifest: root.join("release.manifest.json"),
            rig,
            dir,
            source,
            keys,
        }
    }

    pub fn arcctl(&self, args: &[&str]) -> Output {
        self.rig.arcctl(args)
    }

    pub fn write_manifest(&self) -> Output {
        self.arcctl(&[
            "release",
            "manifest",
            self.dir.to_str().unwrap(),
            "--out",
            self.manifest.to_str().unwrap(),
            "--source",
            self.source.to_str().unwrap(),
        ])
    }

    pub fn signature(&self) -> PathBuf {
        PathBuf::from(format!("{}.sig", self.manifest.display()))
    }

    /// Sign the manifest's exact bytes with the test key (`seed`).
    pub fn sign_with(&self, seed: [u8; 32]) {
        let bytes = fs::read(&self.manifest).unwrap();
        let signature = SigningKey::from_bytes(&seed).sign(&bytes);
        write(
            &self.signature(),
            serde_json::json!({"format_version": 1, "algorithm": "ed25519",
                "key_id": KEY_ID, "signature": hex(&signature.to_bytes())})
            .to_string(),
        );
    }

    pub fn sign(&self) {
        self.sign_with(SEED);
    }

    pub fn verify(&self, key: Option<&Path>) -> Output {
        let mut args = vec![
            "release",
            "verify",
            self.dir.to_str().unwrap(),
            "--manifest",
            self.manifest.to_str().unwrap(),
        ];
        if let Some(key) = key {
            args.extend(["--trusted-key", key.to_str().unwrap()]);
        }
        self.arcctl(&args)
    }

    pub fn manifest_json(&self) -> serde_json::Value {
        serde_json::from_slice(&fs::read(&self.manifest).unwrap()).unwrap()
    }
}

/// The verify output succeeded.
pub fn passed(output: &Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout.clone()).unwrap()
}

/// The refusal names `reason` and `path` and exits non-zero.
pub fn refused(output: &Output, code: &str, reason: &str, path: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{reason} {path}: {output:?}");
    assert!(
        stderr.starts_with(&format!("{code} ({reason}): {path}\n")),
        "expected {reason} naming {path}:\n{stderr}"
    );
}
