//! VND-016 item 1, accepted and failing updates of the installed Codex
//! package through built `arcctl plugins update` and a real daemon. The
//! checksum manifest and signature sit beside the package, never inside
//! it, and the installed package never gains a hook (AT-PLG-02).
use super::support::{manifest_of, manifest_path, Fixture, ADDED, SKILL};
use crate::validator;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

/// No file under HOME is a Codex hook settings file or holds ARC's local
/// hook command.
fn assert_no_hooks(home: &Path) {
    for (path, entry) in validator::tree(home) {
        assert_ne!(
            path.file_name().unwrap(),
            "hooks.json",
            "{}",
            path.display()
        );
        if let validator::Entry::File(bytes) = entry {
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("hooks run codex"), "{}", path.display());
        }
    }
}

/// `plugins package --with-manifest` writes the manifest beside the
/// unchanged package; a correctly signed newer package is verified, shown
/// by a dry run without writing, then installed byte for byte with no new
/// `security.denied` row and the marketplace entry unchanged. Uninstall
/// then removes the package and ARC's marketplace file.
#[test]
fn vnd_016_a_correctly_signed_update_installs_the_new_bytes() {
    let fixture = Fixture::new();
    // `--out` spelled with a trailing `/` still writes the manifest beside
    // the package, never inside it (QA blocker 4).
    let plain = fixture.package_spelled("plain", "/");
    let paths: Vec<_> = validator::tree(&plain).into_keys().collect();
    assert_eq!(
        paths,
        ["plugin.json", "skills", "skills/arc-managed-exec", SKILL].map(std::path::PathBuf::from)
    );
    let written: arc_ipc::plugins::package_update::PackageManifest =
        serde_json::from_slice(&fs::read(manifest_path(&plain)).unwrap()).unwrap();
    assert_eq!(written, manifest_of(&plain));
    assert_eq!(validator::tree(&plain), validator::tree(&fixture.installed));

    let package = fixture.updated("next");
    let before = fixture.state();
    let mut args = fixture.update_args(&package);
    args.push("--dry-run");
    let output = fixture.arcctl(&args);
    assert!(output.status.success(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.ends_with("Dry run: nothing was written.\n"),
        "{stderr}"
    );
    assert!(fixture.state() == before, "a dry run changed the profile");

    // `--package` spelled with a trailing `/` finds the same manifest.
    let slashed = PathBuf::from(format!("{}/", package.display()));
    let output = fixture.update(&slashed);
    assert!(output.status.success(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    for line in [
        "Verified the Codex package update ",
        ": signed by the pinned key arc-release-fixture, 3 files match the manifest.\n",
        &format!("  changed: {SKILL}\n  added: {ADDED}\n"),
        "Updated the ARC package for Codex (user scope) at ",
        "Next step: arcctl plugins health\n",
    ] {
        assert!(stderr.contains(line), "missing {line:?}: {stderr}");
    }
    assert_eq!(
        validator::tree(&fixture.installed),
        validator::tree(&package)
    );
    validator::validate(&fixture.installed).unwrap();
    assert_eq!(fixture.state().1, before.1, "the marketplace entry changed");
    assert_no_hooks(&fixture.daemon.home);
    assert!(fixture.denials().is_empty());

    let again = fixture.update(&package);
    assert!(again.status.success(), "{again:?}");
    assert!(String::from_utf8_lossy(&again.stderr).contains("already holds these bytes"));

    let output = fixture.arcctl(&["plugins", "uninstall", "codex", "--scope", "user"]);
    assert!(output.status.success(), "{output:?}");
    assert!(!fixture.daemon.home.join(".codex").exists());
    assert!(!fixture.daemon.home.join(".agents").exists());
}

/// Keeps a directory read-only, restoring its mode on every exit path so
/// the fixture can be removed.
struct ReadOnly(PathBuf, fs::Permissions);

impl ReadOnly {
    fn new(dir: &Path) -> Self {
        let mode = fs::metadata(dir).unwrap().permissions();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
        Self(dir.to_path_buf(), mode)
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, self.1.clone());
    }
}

/// VND-016 item 1, in-window restore through built arcctl: a correctly
/// signed update first publishes the changed skill, then cannot create the
/// added skill's directory because the installed `skills/` directory is
/// read-only. The journal restores the published file, so the Codex
/// profile is byte-identical and leaves no temporary; the skill's new inode
/// shows ARC really wrote and restored it. Once the directory is writable
/// the same update installs.
#[test]
fn vnd_016_an_update_failing_after_a_published_file_restores_the_previous_bytes() {
    // SAFETY: geteuid has no preconditions.
    let euid = unsafe { libc::geteuid() };
    assert_ne!(
        euid, 0,
        "run as a non-root user: root ignores the read-only fault"
    );
    let fixture = Fixture::new();
    let package = fixture.updated("next");
    let skill = fixture.installed.join(SKILL);
    let inode = fs::metadata(&skill).unwrap().ino();
    let read_only = ReadOnly::new(&fixture.installed.join("skills"));
    let before = fixture.state();
    let output = fixture.update(&package);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.ends_with(
            "Cannot create a package directory. No change made; previous settings restored.\n"
        ),
        "{stderr}"
    );
    assert!(fixture.state() == before, "the Codex profile changed");
    assert_ne!(
        fs::metadata(&skill).unwrap().ino(),
        inode,
        "the changed skill was never published, so nothing was restored"
    );
    drop(read_only);
    assert!(fixture.denials().is_empty());
    let output = fixture.update(&package);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        validator::tree(&fixture.installed),
        validator::tree(&package)
    );
}
