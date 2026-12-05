//! SWP-026 and the `sweeper.project_roots` switch: registration through the
//! one `sweep.roots` operation, the notice once before the write, the
//! derived switch with one `policy.changed` row per change, and pause.
use crate::{
    coordination,
    lab::{age, age_git, exists, repo, Lab},
    sweep_daemon::SweepDaemon,
};
use serde_json::json;

fn switch_changes(lab: &Lab) -> String {
    lab.sql(
        "SELECT json_extract(payload_redacted_json,'$.after.enabled') FROM audit_events
         WHERE event_type='policy.changed' AND entity_id='sweeper.project_roots' ORDER BY rowid",
    )
}

/// SWP-026 items 1-6; `sweeper.project_roots` items 2-3.
#[test]
fn swp026_roots_are_registered_paused_and_removed_with_one_notice_and_an_audited_switch() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let work = lab.work.to_str().unwrap().to_owned();
    let other = lab.other.to_str().unwrap().to_owned();
    // A stale build output that pause/resume must gate.
    let app = repo(
        &lab.daemon.home,
        &lab.path("app"),
        "target/\n",
        &["src/main.rs"],
    );
    crate::lab::write(&app.join("target/debug/app"), 8192);
    age(&app, 40);
    age_git(&app, 40);

    // Item 5: the notice names the canonical folder and the scope, and is
    // printed before the write.
    let relative = lab.daemon.arcctl(&["sweep", "roots", "add", "work"]);
    assert!(relative.status.success(), "{relative:?}");
    let stdout = SweepDaemon::stdout(&relative);
    let notice = stdout
        .find(&format!("Registering {work} for Project Sweep."))
        .unwrap();
    let written = stdout.find(&format!("Registered: {work}")).unwrap();
    assert!(notice < written, "{stdout}");
    for phrase in [
        "30 days",
        "90 days",
        "currently OFF",
        ".env",
        "Permanent removal",
        "arcctl sweep roots pause|remove",
    ] {
        assert!(stdout[..written].contains(phrase), "{phrase}: {stdout}");
    }
    // Once: a second registration of the same folder prints no notice.
    let again = lab.ok(&["sweep", "roots", "add", &work]);
    assert!(!again.contains("Registering"), "{again}");
    assert!(again.contains(&format!("No change: {work}")), "{again}");

    // Items 1-2, 6: two roots coexist; the switch turned ON once.
    let added = lab.register(&lab.other);
    assert_eq!(added["changed"], true);
    let list = lab.daemon.json(&["sweep", "roots", "list"]);
    let paths: Vec<_> = list["roots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["path"].clone())
        .collect();
    assert_eq!(paths, [json!(work), json!(other)]);
    assert!(list["roots"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["state"] == "active"));
    assert_eq!(list["project_roots_enabled"], true);
    let read = lab.daemon.json(&["switch", "get", "sweeper.project_roots"]);
    assert_eq!(
        (read["enabled"].clone(), read["revision"].clone()),
        (json!(true), json!(1))
    );
    assert_eq!(switch_changes(&lab), "1\n");

    // Item 4: a paused root is listed but not walked.
    let paused = lab.daemon.json(&["sweep", "roots", "pause", &work]);
    assert_eq!(paused["roots"][0]["state"], "paused");
    let human = lab.ok(&["sweep", "roots", "list"]);
    assert!(
        human.contains(&format!("{work} · Paused · last scan")),
        "{human}"
    );
    let run = lab.run();
    assert_eq!(run["repositories"], 0, "{run}");
    assert!(exists(&app.join("target")));
    assert!(lab.entry("app/target").is_none());
    lab.daemon.json(&["sweep", "roots", "resume", &work]);
    let run = lab.run();
    assert_eq!(
        (run["repositories"].clone(), run["deleted"].clone()),
        (json!(1), json!(1)),
        "{run}"
    );
    assert!(!exists(&app.join("target")));
    let human = lab.ok(&["sweep", "roots", "list"]);
    let line = human
        .lines()
        .find(|line| line.starts_with(&format!("{work} · Active · last scan 20")))
        .unwrap_or_else(|| panic!("{human}"));
    assert!(
        line.contains(" UTC · next scan 20")
            && line.contains("Candidates 0 · Protected 0 · Reclaimed ")
            && !line.contains(" ms"),
        "{human}"
    );

    // Item 3: a removed root is forgotten and no longer walked.
    let removed = lab.daemon.json(&["sweep", "roots", "remove", &work]);
    assert_eq!(removed["roots"].as_array().unwrap().len(), 1);
    crate::lab::write(&app.join("target/debug/app"), 8192);
    age(&app, 40);
    assert_eq!(lab.run()["repositories"], 0);
    assert!(exists(&app.join("target")));
    // Item 6: OFF with the last root, one more audited change.
    let last = lab.daemon.json(&["sweep", "roots", "remove", &other]);
    assert_eq!(last["project_roots_enabled"], false);
    assert_eq!(switch_changes(&lab), "1\n0\n");
    let read = lab.daemon.json(&["switch", "get", "sweeper.project_roots"]);
    assert_eq!(
        (read["enabled"].clone(), read["revision"].clone()),
        (json!(false), json!(2))
    );
}

/// A missing folder, an overlapping folder and an unknown folder are
/// refused with actionable messages and change nothing.
#[test]
fn swp026_invalid_overlapping_and_unknown_roots_are_refused() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let work = lab.work.to_str().unwrap().to_owned();
    lab.register(&lab.work);
    let missing = lab
        .daemon
        .arcctl(&["sweep", "roots", "add", &format!("{work}-absent")]);
    let stderr = String::from_utf8_lossy(&missing.stderr).into_owned();
    assert!(stderr.starts_with("SWEEP_ROOT_INVALID\n"), "{stderr}");
    std::fs::create_dir_all(lab.path("inner")).unwrap();
    let inner = lab
        .daemon
        .arcctl(&["sweep", "roots", "add", lab.path("inner").to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&inner.stderr).into_owned();
    assert!(
        stderr.starts_with("SWEEP_ROOT_OVERLAP\nThe folder is inside"),
        "{stderr}"
    );
    let unknown = lab
        .daemon
        .arcctl(&["sweep", "roots", "pause", lab.other.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&unknown.stderr).into_owned();
    assert!(
        stderr.starts_with("SWEEP_ROOT_NOT_REGISTERED\n"),
        "{stderr}"
    );
    let list = lab.daemon.json(&["sweep", "roots", "list"]);
    assert_eq!(list["roots"].as_array().unwrap().len(), 1);
    assert_eq!(
        lab.sql("SELECT count(*) FROM audit_events WHERE event_type='policy.changed'"),
        "1\n"
    );
}
