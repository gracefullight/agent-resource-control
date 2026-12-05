//! SWP-030 and AT-SWP-18: every inactivity protection through built arcctl
//! and a real daemon, the symlink swap refused after a crash mid-delete,
//! and restart reconciliation of a DELETING row (the never-read-contents
//! rule is in `sweep_project_more`). SWP-030 item 6 (a candidate on a different filesystem) needs a
//! second mounted filesystem; this host denies disk-image creation and
//! mounting in isolation, so it is reported for reclassification instead of
//! being faked here.
use crate::{
    coordination,
    lab::{age, age_git, age_git_file, exists, repo, write, Holder, Lab},
};
use serde_json::json;
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::Write,
};

/// AT-SWP-18 and SWP-030 items 3–4. Each holder independently protects
/// the same stale tree. Once both holders are gone, the next pass deletes it.
#[test]
fn at_swp_18_cwd_and_open_file_each_protect_the_candidate() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let app = repo(
        &lab.daemon.home,
        &lab.path("app"),
        "target/\n",
        &["src/main.rs"],
    );
    let artifact = app.join("target/debug/app");
    write(&artifact, 8192);
    age(&app, 40);
    age_git(&app, 40);
    lab.register(&lab.work);

    let holder = Holder::cwd(&app, &lab.daemon.home);
    let run = lab.run();
    assert_eq!(
        (run["deleted"].clone(), run["protected"].clone()),
        (json!(0), json!(1)),
        "{run}"
    );
    assert_eq!(
        lab.entry("app/target").unwrap()["protection_reason"],
        "active process"
    );
    assert!(exists(&artifact));
    drop(holder);

    let marker = lab.daemon.home.join("holder-ready");
    let holder = Holder::open(&artifact, &marker);
    let run = lab.run();
    assert_eq!(
        (run["deleted"].clone(), run["protected"].clone()),
        (json!(0), json!(1)),
        "{run}"
    );
    assert_eq!(
        lab.entry("app/target").unwrap()["protection_reason"],
        "open file"
    );
    assert!(exists(&artifact));
    drop(holder);

    let run = lab.run();
    assert_eq!(run["deleted"], 1, "{run}");
    assert!(!exists(&app.join("target")));
    assert_eq!(lab.entry("app/target").unwrap()["state"], "VERIFIED");
}

/// SWP-030 item 2: recent Git activity (HEAD reflog and index 5 days old)
/// with the candidate updated afterwards keeps it, reason
/// `recent Git activity`; once both are old again it is deleted.
#[test]
fn swp030_recent_git_activity_with_a_later_tree_change_keeps_the_candidate() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let app = repo(
        &lab.daemon.home,
        &lab.path("app"),
        "target/\n",
        &["main.rs"],
    );
    write(&app.join("target/artifact"), 4096);
    age(&app, 40);
    age_git(&app, 40);
    // The tree changed after the last Git activity.
    write(&app.join("target/newer"), 64);
    lab.register(&lab.work);
    for (file, source) in [("logs/HEAD", "HEAD reflog"), ("index", "index")] {
        age_git_file(&app, file, 5);
        let run = lab.run();
        assert_eq!(run["deleted"], 0, "{run}");
        let entry = lab.entry("app/target").unwrap();
        assert_eq!(entry["protection_reason"], "recent Git activity", "{entry}");
        assert!(
            entry["last_activity_evidence"]
                .as_str()
                .unwrap()
                .contains(source),
            "{entry}"
        );
        assert!(exists(&app.join("target/artifact")));
        age_git_file(&app, file, 40);
    }
    age(&app, 40);
    age_git(&app, 40);
    let run = lab.run();
    assert_eq!(run["deleted"], json!(1), "{run}");
    assert!(!exists(&app.join("target")));
}

/// SWP-030 item 5. The Git fixture holds revalidation after the daemon
/// has claimed the scanned candidate, so the swap has a fixed ordering.
#[test]
fn swp030_a_root_symlink_swapped_after_the_scan_is_never_deleted() {
    let _serial = coordination::serial();
    let prepared = crate::sweep_daemon::SweepDaemon::prepare();
    prepared.stub(
        "git",
        r#"#!/bin/sh
if [ "$3" = ls-files ] && [ -f "$HOME/armed" ]; then
    if [ -f "$HOME/scanned" ]; then
        exec 4<> "$HOME/release"
        : > "$HOME/revalidating"
        IFS= read -r release <&4 || exit 1
        exec 4>&-
    else
        : > "$HOME/scanned"
    fi
fi
exec /usr/bin/git "$@"
"#,
    );
    let fifo = prepared.home.join("release");
    let pathname = CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: pathname is a NUL-terminated path inside the temporary HOME.
    assert_eq!(unsafe { libc::mkfifo(pathname.as_ptr(), 0o600) }, 0);
    let pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&fifo)
        .unwrap();
    let lab = Lab::from(prepared);
    let app = repo(
        &lab.daemon.home,
        &lab.path("app"),
        "target/\n",
        &["main.rs"],
    );
    write(&app.join("target/artifact"), 4096);
    age(&app, 40);
    age_git(&app, 40);

    lab.set_switch("sweeper.scan_only", true);
    lab.register(&lab.work);
    let run = lab.run();
    assert_eq!(run["scan_only"], true, "{run}");
    assert_eq!(run["deleted"], 0, "{run}");
    assert_eq!(lab.entry("app/target").unwrap()["state"], "ELIGIBLE");
    lab.set_switch("sweeper.scan_only", false);
    fs::File::create(lab.daemon.home.join("armed")).unwrap();

    struct Release(File);
    impl Drop for Release {
        fn drop(&mut self) {
            let _ = self.0.write_all(b"go\n");
        }
    }
    let real = lab.daemon.home.join("work-real");
    let run = std::thread::scope(|scope| {
        let pass = scope.spawn(|| lab.run());
        let release = Release(pipe);
        lab.wait_for("candidate claimed and Git revalidation entered", || {
            lab.daemon.home.join("revalidating").exists()
        });
        assert_eq!(lab.entry("app/target").unwrap()["state"], "CLAIMED");
        fs::rename(&lab.work, &real).unwrap();
        std::os::unix::fs::symlink(&real, &lab.work).unwrap();
        drop(release);
        pass.join().unwrap()
    });
    assert_eq!(run["deleted"], 0, "{run}");
    assert_eq!(
        lab.entry("app/target").unwrap()["protection_reason"],
        "path changed"
    );
    assert!(exists(&real.join("app/target/artifact")));
    assert!(fs::symlink_metadata(&lab.work)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        lab.daemon
            .json(&["sweep", "roots", "remove", lab.work.to_str().unwrap()])["roots"],
        json!([])
    );
}

/// A restart reconciles two DELETING rows from a real scan. The fixture
/// seeds only the interrupted transition, while the daemon is stopped.
#[test]
fn swp030_restart_refuses_changed_identity_and_finishes_unchanged_identity() {
    let _serial = coordination::serial();
    let mut lab = Lab::start();
    let home = lab.daemon.home.clone();
    let changed = repo(&home, &lab.path("changed"), "target/\n", &["main.rs"]);
    let intact = repo(&home, &lab.path("intact"), "target/\n", &["main.rs"]);
    for app in [&changed, &intact] {
        write(&app.join("target/artifact"), 4096);
        age(app, 40);
        age_git(app, 40);
    }
    lab.register(&lab.work);
    lab.set_switch("sweeper.build_artifacts", false);
    let run = lab.run();
    assert_eq!(run["candidates"], 2, "{run}");
    assert_eq!(run["deleted"], 0, "{run}");
    lab.set_switch("sweeper.build_artifacts", true);
    lab.seed_interrupted_deletions();
    let sentinel = home.join("sentinel");
    write(&sentinel.join("keep"), 128);
    fs::rename(changed.join("target"), home.join("target-stale")).unwrap();
    std::os::unix::fs::symlink(&sentinel, changed.join("target")).unwrap();
    lab.restart();
    // The first manual pass after restart uses the same startup
    // reconciliation as the retention tick, before scanning any roots.
    lab.run();
    let rejected = lab.entry("changed/target").unwrap();
    let completed = lab.entry("intact/target").unwrap();
    assert_eq!(rejected["protection_reason"], "path changed", "{rejected}");
    assert!(exists(&sentinel.join("keep")));
    assert!(exists(&home.join("target-stale/artifact")));
    assert!(fs::symlink_metadata(changed.join("target"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(!exists(&intact.join("target")));
    assert_eq!(completed["state"], "VERIFIED", "{completed}");
    let reclaimed = completed["reclaimed_bytes"].as_u64().unwrap();
    assert!(reclaimed >= 4096, "{completed}");
    assert_eq!(
        lab.sql(
            "SELECT json_extract(payload_redacted_json,'$.reclaimed_bytes') FROM audit_events
                 WHERE event_type='gc.delete.completed'"
        ),
        format!("{reclaimed}\n")
    );
}
