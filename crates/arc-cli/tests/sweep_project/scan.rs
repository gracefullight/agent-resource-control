//! The scan and deletion: AT-SWP-15..16, SWP-027, SWP-028, SWP-031, DEC-025,
//! ADR-015 and the build-artifacts switch (AT-SWP-17 is in `sweep_project_more`).
use crate::{
    coordination,
    lab::{age, age_git, age_split, exists, repo, write, Lab},
};
use serde_json::json;
use std::fs;

/// AT-SWP-15 items 1-3, AT-SWP-16, SWP-027 items 1 (low priority: the
/// `ARC_SWEEP_PRIORITY_FILE` seam), 2, 4, SWP-028 item 4,
/// SWP-030 item 7, SWP-031 items 1-4, DEC-025 item 3, ADR-015 items 1-2:
/// the daemon's first periodic pass deletes only the stale
/// gitignored catalogue output of a registered folder.
#[test]
fn at_swp_15_the_periodic_pass_deletes_stale_output_and_nothing_else() {
    let _serial = coordination::serial();
    let prepared = crate::sweep_daemon::SweepDaemon::prepare();
    let home = prepared.home.clone();
    let priority = home.join("priority.log");
    let prepared = prepared.with_env("ARC_SWEEP_PRIORITY_FILE", &priority);
    let work = home.join("work");
    let other = home.join("other");
    let app = repo(
        &home,
        &work.join("app"),
        "target/\n.env\nlocal.db\nscratch/\n",
        &["src/main.rs", "README.md", "dist/keep.js"],
    );
    write(&app.join("target/debug/big"), 1 << 20);
    write(&app.join("target/debug/deps/lib.rlib"), 4096);
    fs::write(app.join(".env"), "TOKEN=fixture\n").unwrap();
    write(&app.join("local.db"), 2048);
    write(&app.join("scratch/notes.txt"), 128);
    let tracked = fs::read(app.join("src/main.rs")).unwrap();
    // A non-Git folder under the root, and an unregistered repository.
    write(&work.join("notes/target/old.o"), 512);
    let legacy = repo(&home, &other.join("legacy"), "target/\n", &["lib.rs"]);
    write(&legacy.join("target/release/legacy"), 4096);
    age(&work, 31);
    // A recent atime never protects (SWP-030 item 7).
    age_split(&app.join("target"), 31, 0);
    age_git(&app, 31);
    age(&other, 60);
    age_git(&legacy, 60);
    let lab = Lab::from(prepared);
    lab.register(&lab.work);
    lab.wait_for("the periodic pass deletes app/target", || {
        lab.entry("app/target")
            .is_some_and(|e| e["state"] == "VERIFIED")
    });
    let entry = lab.entry("app/target").unwrap();
    assert!(!exists(&app.join("target")));
    // SWP-027 item 1: every blocking job of the periodic pass ran with the
    // thread's background state confirmed by the kernel.
    let states = fs::read_to_string(&priority).unwrap();
    assert!(!states.is_empty());
    assert!(
        states.lines().all(|line| line == "background 1"),
        "{states}"
    );
    let reclaimed = entry["reclaimed_bytes"].as_u64().unwrap();
    assert!(reclaimed >= (1 << 20) + 4096, "{entry}");
    assert_eq!(entry["catalogue_class"], "build_output");
    assert!(
        entry["masked_path"].as_str().unwrap().starts_with("~/"),
        "{entry}"
    );
    assert!(
        entry["last_activity_evidence"]
            .as_str()
            .unwrap()
            .starts_with("tree mtime 31 days ago; Git"),
        "{entry}"
    );
    // Tracked files, catalogue-named tracked output and ignored files
    // outside the catalogue are unchanged.
    assert_eq!(fs::read(app.join("src/main.rs")).unwrap(), tracked);
    assert_eq!(
        fs::read_to_string(app.join(".env")).unwrap(),
        "TOKEN=fixture\n"
    );
    for kept in ["README.md", "dist/keep.js", "local.db", "scratch/notes.txt"] {
        assert!(exists(&app.join(kept)), "{kept}");
    }
    assert_eq!(fs::read(app.join("local.db")).unwrap(), vec![b'a'; 2048]);
    assert_eq!(
        fs::read(app.join("scratch/notes.txt")).unwrap(),
        vec![b'a'; 128]
    );
    // Unregistered and non-Git folders: untouched, no ledger row.
    assert!(exists(&legacy.join("target/release/legacy")));
    assert!(exists(&lab.path("notes/target/old.o")));
    assert_eq!(lab.history().len(), 1, "{:?}", lab.history());
    assert_eq!(
        lab.sql("SELECT count(*) FROM resource_objects WHERE resource_type='project_folder' AND canonical_path LIKE '%/work/notes'"),
        "1\n"
    );
    // Every delete has its audit pair with the measured amount.
    let audit = lab.sql(
        "SELECT event_type,coalesce(json_extract(payload_redacted_json,'$.reclaimed_bytes'),'') FROM audit_events
         WHERE event_type LIKE 'gc.delete.%' ORDER BY rowid",
    );
    assert_eq!(
        audit,
        format!("gc.delete.started|\ngc.delete.completed|{reclaimed}\n")
    );
    assert_eq!(
        lab.sql("SELECT r.ownership_level||'|'||g.ownership_evidence FROM gc_operations g JOIN resource_objects r ON r.id=g.resource_id WHERE g.ledger_kind='project'"),
        "A/Declared|registered root\n"
    );
    // The next periodic scan is due 24 h after this one.
    let root = &lab.daemon.json(&["sweep", "roots", "list"])["roots"][0];
    let last = root["last_scan_at_ms"].as_u64().unwrap();
    assert_eq!(
        root["next_scan_at_ms"].as_u64().unwrap(),
        last + 24 * 60 * 60 * 1000
    );
    // The root's own figures: the one deletion is its measured reclaim.
    assert_eq!(root["reclaimed_bytes"], reclaimed, "{root}");
    assert!(root.get("candidate_count").is_none(), "{root}");

    // The default (non-JSON) history prints, per entry, the masked path, the
    // catalogue class, the last-activity evidence and the reclaimed bytes
    // (no Estimated label: this evidence is measured).
    let text = lab.ok(&["sweep", "history", "--kind", "project"]);
    assert_eq!(
        text,
        format!(
            "VERIFIED · project · build_output · {} · last activity: {} · reclaimed {reclaimed} bytes · Permanent removal\n",
            entry["masked_path"].as_str().unwrap(),
            entry["last_activity_evidence"].as_str().unwrap(),
        )
    );
}

/// SWP-028 items 1-3 and 5, `sweeper.build_artifacts` items 1-2, scan-only:
/// every catalogued build output older than 30 days is a candidate, a
/// 29-day one is kept, and OFF or scan-only records without deleting.
#[test]
fn swp028_build_outputs_age_switch_scan_only_and_every_catalogue_name() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let home = lab.daemon.home.clone();
    let names = [
        "target",
        "dist",
        "build",
        "out",
        ".next",
        ".nuxt",
        ".svelte-kit",
        ".turbo",
        ".cache",
        ".parcel-cache",
        "coverage",
        ".pytest_cache",
        "__pycache__",
        ".mypy_cache",
        ".gradle",
        "DerivedData",
        ".build",
        "cmake-build-debug",
    ];
    let ignore: String =
        names.iter().map(|n| format!("{n}/\n")).collect::<String>() + "bin/\nobj/\n";
    let app = repo(
        &home,
        &lab.path("app"),
        &ignore,
        &["main.rs", "dotnet/App.csproj"],
    );
    for name in names {
        write(&app.join(name).join("artifact"), 1024);
    }
    write(&app.join("android/app/build/apk"), 1024);
    write(&app.join("dotnet/bin/App.dll"), 1024);
    write(&app.join("dotnet/obj/App.o"), 1024);
    write(&app.join("tools/bin/run"), 64);
    let young = repo(&home, &lab.path("young"), "target/\n", &["lib.rs"]);
    write(&young.join("target/x"), 1024);
    age(&lab.work, 31);
    age(&young, 29);
    age_git(&app, 31);
    age_git(&young, 60);
    lab.register(&lab.work);
    let expected = names.len() as u64 + 3;
    let read = lab
        .daemon
        .json(&["switch", "get", "sweeper.build_artifacts"]);
    assert_eq!(read["enabled"], true);
    assert_eq!(read["revision"], 0);

    lab.set_switch("sweeper.scan_only", true);
    let run = lab.run();
    assert_eq!(
        (
            run["scan_only"].clone(),
            run["gate"].clone(),
            run["deleted"].clone()
        ),
        (json!(true), json!("scan only"), json!(0)),
        "{run}"
    );
    lab.set_switch("sweeper.scan_only", false);
    lab.set_switch("sweeper.build_artifacts", false);
    let read = lab
        .daemon
        .json(&["switch", "get", "sweeper.build_artifacts"]);
    assert_eq!(
        (read["enabled"].clone(), read["revision"].clone()),
        (json!(false), json!(1))
    );
    let run = lab.run();
    assert_eq!(
        (run["candidates"].clone(), run["deleted"].clone()),
        (json!(expected + 1), json!(0)),
        "{run}"
    );
    let entry = lab.entry("app/target").unwrap();
    assert_eq!(entry["state"], "ELIGIBLE");
    assert!(
        entry["estimated_bytes"].as_u64().unwrap() >= 1024,
        "{entry}"
    );
    assert!(exists(&app.join("target/artifact")));
    let entries = lab.history();
    for name in names.iter().chain(&["bin", "obj"]) {
        assert!(
            entries.iter().any(|entry| {
                entry["masked_path"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!("/app/{name}"))
                    && entry["catalogue_class"] == "build_output"
            }),
            "{name}"
        );
    }
    assert_eq!(
        lab.sql(
            "SELECT count(*) FROM resource_objects WHERE resource_type='project_build_output'
                 AND canonical_path LIKE '%/android/app/build'"
        ),
        "1\n"
    );
    for name in names
        .iter()
        .skip(1)
        .chain(&["android/app/build", "dotnet/bin", "dotnet/obj"])
    {
        let fixture = app.join(name);
        assert!(
            exists(&fixture),
            "{name} should be kept with the switch off"
        );
        fs::remove_dir_all(fixture).unwrap();
    }
    lab.set_switch("sweeper.build_artifacts", true);
    let run = lab.run();
    assert_eq!(run["deleted"], json!(1), "{run}");
    assert!(!exists(&app.join("target")));
    assert!(
        exists(&app.join("tools/bin/run")),
        "bin/ without a .NET project"
    );
    assert!(lab.entry("tools/bin").is_none());
    let young_entry = lab.entry("young/target").unwrap();
    assert_eq!(young_entry["protection_reason"], "recently modified");
    assert!(exists(&young.join("target/x")));
    assert!(lab
        .history()
        .iter()
        .all(|e| e["catalogue_class"] == "build_output"));
    assert_eq!(
        lab.sql("SELECT count(*) FROM audit_events WHERE event_type='policy.changed' AND entity_id='sweeper.build_artifacts'"),
        "2\n"
    );
}
