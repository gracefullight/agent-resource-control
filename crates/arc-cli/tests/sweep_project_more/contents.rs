//! SWP-027 item 5 and SWP-031 item 2 through built `arcctl` and a real
//! daemon: the scan never reads file contents, and a local database inside
//! an otherwise eligible catalogue tree is never deleted.
use crate::{
    coordination,
    lab::{age, age_git, exists, fifo, repo, write, Lab},
};
use serde_json::json;
use std::{
    fs,
    os::unix::fs::{FileTypeExt, PermissionsExt},
};

/// SWP-027 item 5: the scan never reads file contents. Named pipes inside
/// the stale candidate and in an ignored folder outside the catalogue would
/// block any read until a writer appears (none ever does), so a content read
/// would stall the pass past its deadline; an unreadable file inside the
/// candidate is deleted too, and the tracked file and the outside pipe stay.
#[test]
fn swp027_the_scan_never_reads_file_contents() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let app = repo(
        &lab.daemon.home,
        &lab.path("app"),
        "target/\nscratch/\n",
        &["src/main.rs"],
    );
    let secret = app.join("target/secret.bin");
    write(&secret, 4096);
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    fifo(&app.join("target/pipe"));
    fifo(&app.join("scratch/pipe"));
    age(&app, 40);
    age_git(&app, 40);
    lab.register(&lab.work);
    let run = lab.run();
    assert_eq!(run["deleted"], json!(1), "{run}");
    assert!(!exists(&app.join("target")));
    assert!(exists(&app.join("src/main.rs")));
    assert!(fs::symlink_metadata(app.join("scratch/pipe"))
        .unwrap()
        .file_type()
        .is_fifo());
}

/// SWP-031 item 2 (local database): a SQLite database and its journal
/// inside an otherwise stale, gitignored `target/` keep that whole tree,
/// recorded as protected project data, while a separate stale `build/`
/// tree of the same repository is still removed in the same pass.
#[test]
fn swp031_a_local_database_inside_a_stale_build_tree_is_never_deleted() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let app = repo(
        &lab.daemon.home,
        &lab.path("app"),
        "target/\nbuild/\n",
        &["src/main.rs"],
    );
    write(&app.join("target/debug/big"), 8192);
    write(&app.join("target/dev/app.sqlite"), 2048);
    write(&app.join("target/dev/app.sqlite-wal"), 512);
    write(&app.join("build/out/bundle.js"), 4096);
    age(&app, 40);
    age_git(&app, 40);
    lab.register(&lab.work);
    let run = lab.run();
    assert_eq!(run["deleted"], json!(1), "{run}");
    assert!(
        !exists(&app.join("build")),
        "the stale control tree is removed"
    );
    assert_eq!(
        fs::read(app.join("target/dev/app.sqlite")).unwrap(),
        vec![b'a'; 2048]
    );
    assert_eq!(
        fs::read(app.join("target/dev/app.sqlite-wal")).unwrap(),
        vec![b'a'; 512]
    );
    assert!(exists(&app.join("target/debug/big")));
    let kept = lab.entry("app/target").unwrap();
    assert_eq!(
        kept["protection_reason"], "protected project data",
        "{kept}"
    );
    assert!(kept.get("reclaimed_bytes").is_none(), "{kept}");
    let removed = lab.entry("app/build").unwrap();
    assert_eq!(removed["state"], "VERIFIED", "{removed}");
    assert!(
        removed["reclaimed_bytes"].as_u64().unwrap() >= 4096,
        "{removed}"
    );
}
