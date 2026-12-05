use super::*;
use arc_ipc::plugins::package_update::{DetachedSignature, TrustedKey, TrustedKeys};
use ed25519_dalek::{Signer, SigningKey};
use std::os::unix::fs::symlink;

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let id = arc_core::process_identity::random_job_id().unwrap();
        let root = std::env::temp_dir().join(format!("arc-signed-unit-{id}"));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SEED: [u8; 32] = [7; 32];

fn key(seed: [u8; 32]) -> SigningKey {
    SigningKey::from_bytes(&seed)
}

fn keys() -> TrustedKeys {
    TrustedKeys {
        format_version: 1,
        keys: vec![TrustedKey {
            key_id: "arc-fixture".into(),
            algorithm: "ed25519".into(),
            public_key: hex(key(SEED).verifying_key().as_bytes()),
        }],
    }
}

fn write_files(dir: &Path, files: &[PackageFile]) {
    for (path, bytes) in files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
}

fn sign(package: &Path, manifest: &PackageManifest, seed: [u8; 32], key_id: &str) {
    let bytes = serde_json::to_vec_pretty(manifest).unwrap();
    fs::write(manifest_path(package), &bytes).unwrap();
    let signature = DetachedSignature {
        format_version: 1,
        algorithm: "ed25519".into(),
        key_id: key_id.into(),
        signature: hex(&key(seed).sign(&bytes).to_bytes()),
    };
    fs::write(
        signature_path(package),
        serde_json::to_vec(&signature).unwrap(),
    )
    .unwrap();
}

fn files() -> Vec<PackageFile> {
    vec![
        ("a.json".into(), b"{}".to_vec()),
        ("dir/b.md".into(), b"b".to_vec()),
    ]
}

/// A signed package of [`files`] in `dir/package`.
fn signed(dir: &Dir) -> PathBuf {
    let package = dir.0.join("package");
    write_files(&package, &files());
    sign(
        &package,
        &manifest(VendorId::Codex, &files()).unwrap(),
        SEED,
        "arc-fixture",
    );
    package
}

fn check(dir: &Dir, package: &Path) -> Result<verify::Verified, Refused> {
    verify::verify(package, VendorId::Codex, &keys(), &dir.0.join("keys.json"))
}

/// The manifest lists every file with its SHA-256 in path order, and a
/// correctly signed package verifies to exactly its files.
#[test]
fn a_signed_package_verifies() {
    let mut reversed = files();
    reversed.reverse();
    let manifest = manifest(VendorId::Codex, &reversed).unwrap();
    assert_eq!(manifest.files[0].path, "a.json");
    assert_eq!(
        manifest.files[0].sha256,
        "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
    );
    let dir = Dir::new();
    let verified = check(&dir, &signed(&dir)).unwrap();
    assert_eq!(verified.files, files());
    assert_eq!(verified.key_id, "arc-fixture");
}

/// One way to damage a signed package.
type Damage = Box<dyn Fn(&Path)>;

/// Each failed check names itself and its subject.
#[test]
fn each_failed_check_is_named() {
    let cases: Vec<(&str, UpdateCheck, Damage)> = vec![
        (
            "dir/b.md",
            UpdateCheck::FileTampered,
            Box::new(|p| fs::write(p.join("dir/b.md"), "x").unwrap()),
        ),
        (
            "extra",
            UpdateCheck::ChecksumMismatch,
            Box::new(|p| fs::write(p.join("extra"), "x").unwrap()),
        ),
        (
            "dir/b.md",
            UpdateCheck::ChecksumMismatch,
            Box::new(|p| fs::remove_file(p.join("dir/b.md")).unwrap()),
        ),
        (
            ".sig",
            UpdateCheck::SignatureMissing,
            Box::new(|p| fs::remove_file(signature_path(p)).unwrap()),
        ),
        (
            ".sig",
            UpdateCheck::SignatureInvalid,
            Box::new(|p| {
                let mut bytes = fs::read(manifest_path(p)).unwrap();
                bytes.push(b'\n');
                fs::write(manifest_path(p), bytes).unwrap();
            }),
        ),
        (
            "keys.json",
            UpdateCheck::KeyUnknown,
            Box::new(|p| {
                sign(
                    p,
                    &manifest(VendorId::Codex, &files()).unwrap(),
                    [9; 32],
                    "other",
                );
            }),
        ),
        (
            "link",
            UpdateCheck::PathEscape,
            Box::new(|p| symlink("/tmp", p.join("link")).unwrap()),
        ),
        (
            ".json",
            UpdateCheck::ChecksumMismatch,
            Box::new(|p| {
                sign(
                    p,
                    &manifest(VendorId::Pi, &files()).unwrap(),
                    SEED,
                    "arc-fixture",
                );
            }),
        ),
    ];
    for (subject, expected, damage) in cases {
        let dir = Dir::new();
        let package = signed(&dir);
        damage(&package);
        let refused = check(&dir, &package).unwrap_err();
        assert_eq!(refused.check, expected, "{refused:?}");
        assert!(refused.subject.ends_with(subject), "{refused:?}");
    }
    for path in [
        "/etc/passwd",
        "../a.json",
        "dir/../../a.json",
        "dir//b.md",
        "./a.json",
    ] {
        let dir = Dir::new();
        let package = signed(&dir);
        let mut listed = manifest(VendorId::Codex, &files()).unwrap();
        listed.files[0].path = path.into();
        sign(&package, &listed, SEED, "arc-fixture");
        let refused = check(&dir, &package).unwrap_err();
        assert_eq!(
            (refused.check, refused.subject.as_str()),
            (UpdateCheck::PathEscape, path)
        );
    }
    let dir = Dir::new();
    let package = signed(&dir);
    let mut listed = manifest(VendorId::Codex, &files()).unwrap();
    listed.files[1].sha256 = "ABC".into();
    sign(&package, &listed, SEED, "arc-fixture");
    let refused = check(&dir, &package).unwrap_err();
    assert_eq!(refused.check, UpdateCheck::ChecksumMismatch);
    assert!(
        refused.detail.contains("not a SHA-256 digest"),
        "{refused:?}"
    );
}

/// A missing, malformed or repeated trusted-key file is an actionable
/// error before any verification.
#[test]
fn trusted_key_files_are_strict() {
    let dir = Dir::new();
    let path = dir.0.join("keys.json");
    assert!(verify::load_keys(&path)
        .unwrap_err()
        .contains("does not exist"));
    fs::write(&path, serde_json::to_vec(&keys()).unwrap()).unwrap();
    assert_eq!(verify::load_keys(&path).unwrap(), keys());
    let mut repeated = keys();
    repeated.keys.push(repeated.keys[0].clone());
    let mut short = keys();
    short.keys[0].public_key = "00".into();
    let empty = TrustedKeys {
        format_version: 1,
        keys: vec![],
    };
    for bad in [repeated, short, empty] {
        fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        let error = verify::load_keys(&path).unwrap_err();
        assert!(
            error.starts_with("PLUGINS_UPDATE_KEYS_INVALID\n"),
            "{error}"
        );
        assert!(error.ends_with("Nothing was written."), "{error}");
    }
}

/// The refusal names the check and subject, says the installed version is
/// unchanged and ends with "Nothing was written.".
#[test]
fn the_refusal_message_has_the_contract_layout() {
    let request = UpdateRequest {
        vendor: VendorId::Codex,
        package: Path::new("/p"),
        trusted_keys: Path::new("/k"),
        scope: Scope::User,
        workspace: None,
        dry_run: true,
    };
    let refused = Refused {
        check: UpdateCheck::KeyUnknown,
        subject: "/k".into(),
        detail: "Key /k.".into(),
    };
    let text = refusal::refuse(&request, Path::new("/root"), &refused);
    assert_eq!(
        text,
        "UNTRUSTED_ADAPTER: the package update review failed (key_unknown).\nKey /k.\n\
Dry run: the refusal was not recorded.\nInstalled version unchanged: the Codex package at /root \
keeps its current bytes.\nNothing was written."
    );
    let record = refusal::record(&request, &refused);
    assert!(record.is_valid());
    assert_eq!(record.subject, "/k");
}

/// AT-PLG-03 in-window half for VND-016: a real SIGINT delivered to the
/// updating thread right after the first file is published is held by the
/// journal window; every changed, added and removed file is restored.
#[test]
fn vnd_016_a_signal_after_a_published_file_restores_the_previous_bytes() {
    let dir = Dir::new();
    let root = dir.0.join("installed");
    let previous = files();
    write_files(&root, &previous);
    let next = vec![
        ("a.json".into(), b"{\"new\":true}".to_vec()),
        ("new/c.md".into(), b"c".to_vec()),
    ];
    let plan = apply::Plan::new(&root, previous.clone(), next.clone());
    assert!(plan
        .describe()
        .contains("  changed: a.json\n  added: new/c.md\n  removed: dir/b.md\n"));
    let mut out = Vec::new();
    let error = apply::apply_with(&plan, &mut out, &mut || {
        // SAFETY: pthread_self names the live calling thread.
        assert_eq!(
            unsafe { libc::pthread_kill(libc::pthread_self(), libc::SIGINT) },
            0
        );
    })
    .unwrap_err();
    assert_eq!(
        error,
        "Install cancelled by SIGINT. No change made; previous settings restored."
    );
    assert_eq!(
        String::from_utf8(std::mem::take(&mut out)).unwrap(),
        "  written: a.json\n  written: new/c.md\n  deleted: dir/b.md\n"
    );
    assert_eq!(
        super::super::install_core::read_package_dir(&root).unwrap(),
        previous
    );
    assert!(!root.join("new").exists());
    apply::apply(&plan, &mut out).unwrap();
    assert_eq!(
        super::super::install_core::read_package_dir(&root).unwrap(),
        next
    );
    assert!(!root.join("dir").exists());
    assert!(apply::Plan::new(&root, next.clone(), next).is_empty());
}

/// The manifest and signature sit beside the package directory however it
/// is spelled: a trailing `/` or `.` names the same sibling files, never a
/// file inside the package, and a signed package given with a trailing `/`
/// verifies (QA blocker 4).
#[test]
fn the_manifest_sits_beside_a_package_spelled_with_a_trailing_slash() {
    for spelled in [
        "dist/arc",
        "dist/arc/",
        "dist/arc/.",
        "dist//arc//",
        "./dist/arc/",
    ] {
        let expected = if spelled.starts_with("./") {
            "./dist/arc"
        } else {
            "dist/arc"
        };
        assert_eq!(
            manifest_path(Path::new(spelled)),
            PathBuf::from(format!("{expected}.arc-manifest.json")),
            "{spelled}"
        );
        assert_eq!(
            signature_path(Path::new(spelled)),
            PathBuf::from(format!("{expected}.arc-manifest.json.sig")),
            "{spelled}"
        );
    }
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(
        manifest_path(Path::new("dist/..")),
        PathBuf::from(format!("{}.arc-manifest.json", cwd.display()))
    );
    let dir = Dir::new();
    let package = signed(&dir);
    let mut slashed = package.clone().into_os_string();
    slashed.push("/");
    let verified = check(&dir, Path::new(&slashed)).unwrap();
    assert_eq!(verified.files, files());
    assert!(!package.join(".arc-manifest.json").exists());
}
