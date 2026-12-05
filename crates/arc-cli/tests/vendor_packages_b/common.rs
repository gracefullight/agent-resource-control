//! Lane B's package-test steps over the contract harness: consent and dry
//! run, the verbatim Undo, and deterministic generation checks. The
//! install core prints "Installed the ARC package" on success.
use crate::vendor_lane_support::{snapshot, Lane};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// `arcctl` on the fixture PATH, so a printed `arcctl ...` line runs
/// verbatim; idempotent per fixture.
pub fn link_arcctl(lane: &Lane) {
    let link = lane.daemon.fixture.root.join("bin/arcctl");
    if !link.exists() {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_arcctl"), link).unwrap();
    }
}

/// `--dry-run` prints the notice and writes nothing; the install prints
/// the notice before its first write. Returns the notice's Undo command.
pub fn install_package(lane: &Lane, args: &[&str], files: &[PathBuf]) -> String {
    let before = snapshot(files);
    let mut dry = args.to_vec();
    dry.push("--dry-run");
    let output = lane.arcctl_ok(&dry);
    let stderr = text(&output.stderr);
    assert!(stderr.contains("Nothing has been written yet"), "{stderr}");
    assert!(stderr.contains("Dry run: nothing was written."), "{stderr}");
    assert_eq!(snapshot(files), before, "the dry run wrote nothing");
    let output = lane.arcctl_ok(args);
    let stderr = text(&output.stderr);
    let notice = stderr.find("Nothing has been written yet").expect("notice");
    let installed = stderr
        .find("Installed the ARC package")
        .expect("result line");
    assert!(
        notice < installed,
        "the notice precedes the write: {stderr}"
    );
    assert_ne!(snapshot(files), before, "the install wrote");
    stderr
        .lines()
        .find_map(|line| line.strip_prefix("Undo: "))
        .expect("an Undo line")
        .to_owned()
}

/// Run a printed command verbatim in the vendor shell; it must succeed.
pub fn run_verbatim(lane: &Lane, command: &str) {
    link_arcctl(lane);
    let output = lane
        .daemon
        .output(&mut lane.shell(&lane.project, command), "printed command");
    assert!(output.status.success(), "{command}: {output:?}");
}

/// Every file under `root` as (sorted relative path, bytes).
pub fn files_under(root: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, relative: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<_> = fs::read_dir(root.join(relative))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        for entry in entries {
            let path = relative.join(entry.file_name().unwrap());
            if entry.is_dir() {
                walk(root, &path, out);
            } else {
                out.push((
                    path.to_string_lossy().into_owned(),
                    fs::read(&entry).unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, Path::new(""), &mut out);
    out
}

/// User-owned files beside the package locations, written before the
/// Undo snapshot, so a byte-exact restore proves the user's bytes and
/// directories survive, not only that ARC's files are gone.
pub fn seed_user_files(files: &[(PathBuf, &[u8])]) {
    for (path, bytes) in files {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}
