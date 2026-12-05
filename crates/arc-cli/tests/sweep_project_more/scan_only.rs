//! SRS 12.14 execution: with `sweeper.scan_only` ON only the candidate and
//! its estimated size are recorded. Through built `arcctl` and a real
//! daemon: a stale gitignored `target/` in a registered repository is
//! recorded with estimated bytes, its contents are preserved, nothing is
//! reclaimed and no `gc.delete.*` audit row is written while the switch
//! stays ON; turning it OFF is what lets the next pass delete.
use crate::{
    coordination,
    lab::{age, age_git, exists, repo, write, Lab},
};
use serde_json::json;
use std::fs;

const BIG: usize = 1 << 20;
const SMALL: usize = 4096;

#[test]
fn sweeper_scan_only_records_the_candidate_and_estimate_but_deletes_nothing() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let app = repo(
        &lab.daemon.home,
        &lab.path("app"),
        "target/\n",
        &["src/main.rs"],
    );
    write(&app.join("target/debug/big"), BIG);
    write(&app.join("target/debug/deps/lib.rlib"), SMALL);
    age(&app, 31);
    age_git(&app, 31);

    // ON before registration, so no pass (periodic or manual) can delete.
    lab.set_switch("sweeper.scan_only", true);
    lab.register(&lab.work);
    let run = lab.run();
    assert_eq!(run["scan_only"], true, "{run}");
    assert_eq!(run["deleted"], 0, "{run}");
    assert_eq!(run["reclaimed_bytes"], 0, "{run}");
    assert!(run["candidates"].as_u64().unwrap() >= 1, "{run}");
    let human = lab.ok(&["sweep", "run", "--now", "--kind", "project"]);
    assert!(
        human.contains("(Scan only: no deletion)")
            && human.contains("0 deleted")
            && human.contains("0 bytes reclaimed"),
        "{human}"
    );

    // The candidate and its estimated size are in the history; no reclaim.
    let entry = lab.entry("app/target").expect("the candidate is recorded");
    assert_eq!(entry["state"], "ELIGIBLE", "{entry}");
    assert_eq!(entry["catalogue_class"], "build_output", "{entry}");
    let estimated = entry["estimated_bytes"].as_u64().unwrap();
    assert!(estimated >= (BIG + SMALL) as u64, "{entry}");
    assert!(entry.get("reclaimed_bytes").is_none(), "{entry}");
    assert_eq!(lab.history().len(), 1, "{:?}", lab.history());
    let text = lab.ok(&["sweep", "history", "--kind", "project"]);
    assert!(
        text.starts_with("ELIGIBLE · project · build_output · ")
            && text.contains(&format!(" · about {estimated} bytes"))
            && !text.contains("reclaimed")
            && !text.contains("Permanent removal"),
        "{text}"
    );
    let roots = lab.daemon.json(&["sweep", "roots", "list"]);
    assert_eq!(roots["roots"][0]["candidate_count"], 1, "{roots}");
    assert!(
        roots["roots"][0].get("reclaimed_bytes").is_none(),
        "{roots}"
    );

    // The directory is untouched, byte for byte, and nothing was deleted.
    assert_eq!(fs::read(app.join("target/debug/big")).unwrap().len(), BIG);
    assert_eq!(
        fs::read(app.join("target/debug/deps/lib.rlib")).unwrap(),
        vec![b'a'; SMALL]
    );
    assert_eq!(
        lab.sql("SELECT count(*) FROM audit_events WHERE event_type LIKE 'gc.delete.%'"),
        "0\n"
    );
    assert_eq!(
        lab.sql("SELECT event_type FROM audit_events WHERE event_type LIKE 'gc.%' ORDER BY rowid"),
        "gc.candidate.found\n"
    );
    let read = lab.daemon.json(&["switch", "get", "sweeper.scan_only"]);
    assert_eq!(
        read["enabled"],
        json!(true),
        "scan-only is still ON: {read}"
    );

    // Contrast: only the switch kept it; OFF, the next pass deletes it.
    lab.set_switch("sweeper.scan_only", false);
    let run = lab.run();
    assert_eq!(run["deleted"], 1, "{run}");
    assert!(!exists(&app.join("target")));
    let entry = lab.entry("app/target").unwrap();
    assert_eq!(entry["state"], "VERIFIED", "{entry}");
    assert!(entry["reclaimed_bytes"].as_u64().unwrap() >= (BIG + SMALL) as u64);
    assert_eq!(
        lab.sql("SELECT event_type FROM audit_events WHERE event_type LIKE 'gc.delete.%' ORDER BY rowid"),
        "gc.delete.started\ngc.delete.completed\n"
    );
}
