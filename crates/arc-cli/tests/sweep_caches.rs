//! Lane B, Cache / Artifact GC with Disk Pressure (`sweeper.cache`,
//! `sweeper.shared_cache`, `sweeper.disk_pressure`, sweep kind `cache`; SRS
//! 12.10, 12.11): built `arcctl` against a real resident daemon in a
//! temporary HOME. Lane-owned target (conversation-cache contract); the
//! contract ships one seam test on existing behaviour and Lane B adds its
//! named tests here and under `sweep_caches/`.
//!
//! Each named test starts its own daemon with explicit internal limits
//! (`ARC_SWEEP_LIMITS_FILE`), the sweep clock (`ARC_SWEEP_CLOCK_SHIFT_FILE`)
//! and the cache trace seam, runs fixture builds through built
//! `arcctl exec -- cargo build` (a PROVEN `cache_scope` birth) and waits
//! only on observed state.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "sweep_project/lab.rs"]
mod lab;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_caches/pressure.rs"]
mod pressure;
#[path = "sweep_caches/rig.rs"]
mod rig;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use rig::{allocated, snapshot, Rig};
use serde_json::json;
use std::fs;
use sweep_daemon::SweepDaemon;

/// Contract seam: the three cache switches are registered with their SRS
/// 15.5 defaults (`sweeper.cache` and `sweeper.disk_pressure` ON,
/// `sweeper.shared_cache` OFF) on the existing switch route with one
/// `policy.changed` row per change, and `sweep scan --kind cache` is
/// accepted with one `{kind, result}` line.
#[test]
fn seam_cache_switches_round_trip_with_one_policy_changed_row_per_change() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    sweep_daemon::assert_switch_round_trip(&daemon, "sweeper.cache", true);
    sweep_daemon::assert_switch_round_trip(&daemon, "sweeper.shared_cache", false);
    sweep_daemon::assert_switch_round_trip(&daemon, "sweeper.disk_pressure", true);
    sweep_daemon::assert_scan_names_kind(&daemon, "cache");
}

/// Whether `classes` holds `wanted` in order (other `gc.*` rows may sit
/// between them).
fn in_order(classes: &[String], wanted: &[&str]) -> bool {
    let mut rest = classes.iter();
    wanted.iter().all(|w| rest.any(|c| c == w))
}

/// SWP-015 items 1 and 3, switch row `sweeper.cache` ON: a rebuildable
/// cache created by a tracked build, inactive past the threshold, is removed
/// (staged, purged, nothing archived) with its measured reclaimed allocated
/// bytes and `gc.*` audit rows. The user's own build output, a catalogue
/// directory holding a non-rebuildable file, a live build's cache, a folder
/// where no tracked build ran and every non-catalogue file keep every byte.
#[test]
fn swp_015_owned_inactive_cache_is_removed_with_measured_bytes_and_everything_else_is_kept() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let project = rig.folder("proj-a");
    // Before any tracked build: the user's own output and project files.
    fs::create_dir_all(project.join("dist")).unwrap();
    fs::write(project.join("dist/app.js"), b"user build").unwrap();
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("src/main.rs"), b"fn main() {}\n").unwrap();
    fs::write(project.join("notes.txt"), b"keep me").unwrap();
    rig.build(&project, &["target", "build"]);
    fs::write(project.join("build/.env"), b"SECRET=1\n").unwrap();
    let elsewhere = rig.folder("elsewhere");
    fs::create_dir_all(elsewhere.join("target")).unwrap();
    fs::write(elsewhere.join("target/out"), b"never ours").unwrap();
    let live = rig.folder("proj-live");
    rig.build(&live, &["target"]);
    let _holder = lab::Holder::cwd(&live, rig.home());
    rig.age_days(40);
    let birth = rig.sql(&format!(
        "SELECT b.source,b.ownership_level,b.sweep_kind FROM resource_births_gc b
         JOIN resource_objects r ON r.id=b.resource_id WHERE r.canonical_path='{}'",
        project.display()
    ));
    assert_eq!(birth, "exec|PROVEN|cache\n");

    let scan = rig.scan();
    assert_eq!(scan["state"], "observed", "{scan}");
    assert_eq!(
        (scan["candidates"].clone(), scan["protected"].clone()),
        (json!(4), json!(3)),
        "{scan}"
    );
    let inventory = rig.inventory();
    let line = |suffix: &str| {
        inventory
            .lines()
            .find(|l| l.contains(suffix))
            .unwrap_or_else(|| panic!("{suffix}: {inventory}"))
            .to_owned()
    };
    assert!(line("/proj-a/target")
        .starts_with("  ELIGIBLE · cache · rebuildable cache · removed permanently"));
    assert!(
        line("/proj-a/build").contains("protected: not rebuildable"),
        "{inventory}"
    );
    assert!(
        line("/proj-a/dist").contains("protected: ownership_unverified"),
        "{inventory}"
    );
    assert!(
        line("/proj-live/target").contains("protected: live build"),
        "{inventory}"
    );
    assert!(
        !inventory.contains("elsewhere") && !inventory.contains("/src"),
        "{inventory}"
    );

    let kept = [
        snapshot(&project.join("build")),
        snapshot(&project.join("dist")),
        snapshot(&project.join("src")),
        snapshot(&elsewhere),
        snapshot(&live.join("target")),
    ];
    let before = allocated(&project.join("target"));
    assert!(before >= 64 * 1024, "{before}");
    let result = rig.run();
    assert_eq!(
        (result["deleted"].clone(), result["failed"].clone()),
        (json!(1), json!(0)),
        "{result}"
    );
    assert_eq!(result["reclaimed_bytes"], json!(before), "{result}");
    assert!(!lab::exists(&project.join("target")));
    let after = [
        snapshot(&project.join("build")),
        snapshot(&project.join("dist")),
        snapshot(&project.join("src")),
        snapshot(&elsewhere),
        snapshot(&live.join("target")),
    ];
    assert_eq!(after, kept);
    assert_eq!(fs::read(project.join("notes.txt")).unwrap(), b"keep me");

    let entry = rig.entry(&project.join("target"));
    assert_eq!(entry["state"], "VERIFIED", "{entry}");
    assert_eq!(entry["reclaimed_bytes"], json!(before), "{entry}");
    let classes = rig.audit_classes(&project.join("target"));
    assert!(
        in_order(
            &classes,
            &[
                "gc.candidate.found",
                "gc.delete.started",
                "gc.delete.completed"
            ]
        ),
        "{classes:?}"
    );
    let completed = rig.sql(
        "SELECT json_extract(payload_redacted_json,'$.reclaimed_bytes') FROM audit_events
         WHERE event_type='gc.delete.completed'
         AND json_extract(payload_redacted_json,'$.kind')='cache'",
    );
    assert_eq!(completed, format!("{before}\n"));
    // MET-019, MTR-012 item 2: the cache kind's measured reclaim is counted.
    let metrics = rig.daemon().json(&["sweep", "metrics"]);
    let reclaimed = &metrics["gc.reclaimed.allocated_bytes"];
    assert_eq!(reclaimed, &json!(before), "{metrics}");
    let history = rig.text(&["sweep", "history", "--kind", "cache"]);
    assert!(
        history.contains(&format!("reclaimed {before} bytes · Permanent removal")),
        "{history}"
    );
    let lower = history.to_lowercase();
    assert!(
        !lower.contains("undo") && !lower.contains("restore"),
        "{history}"
    );
    // No archive: no copy of the removed tree is left anywhere ARC writes.
    let data = rig
        .daemon()
        .fixture
        .database
        .parent()
        .unwrap()
        .to_path_buf();
    for root in [fs::canonicalize(rig.home()).unwrap(), data] {
        let names: Vec<_> = snapshot(&root)
            .into_iter()
            .filter(|(path, _)| path.to_str().unwrap().contains("blob."))
            .filter(|(path, _)| !path.starts_with(project.join("build")))
            .filter(|(path, _)| !path.starts_with(live.join("target")))
            .collect();
        assert!(names.is_empty(), "{names:?}");
    }
}

/// SWP-015 item 2, R-012 items 1-2, switch rows `sweeper.cache` and
/// `sweeper.shared_cache`: with `sweeper.cache` OFF every cache is listed
/// and kept; back ON a rebuildable cache is removed while a shared
/// dependency cache stays protected `sweeper.shared_cache off` (its
/// default); with that switch ON only the verified scope (the tracked
/// build's own `node_modules`) is removed, never an unowned one.
#[test]
fn swp_015_r_012_cache_switch_off_keeps_and_shared_caches_need_their_own_switch() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let app = rig.folder("app");
    rig.build(&app, &["target", "node_modules"]);
    let other = rig.folder("other");
    fs::create_dir_all(other.join("node_modules/pkg")).unwrap();
    rig.build(&other, &[]);
    rig.age_days(100);
    assert_eq!(
        rig.json(&["switch", "get", "sweeper.shared_cache"])["enabled"],
        json!(false)
    );

    rig.set_switch("sweeper.cache", false);
    let off = rig.run();
    assert_eq!(
        (
            off["deleted"].clone(),
            off["scan_only"].clone(),
            off["gate"].clone()
        ),
        (json!(0), json!(true), json!("sweeper.cache off")),
        "{off}"
    );
    assert!(app.join("target").is_dir() && app.join("node_modules").is_dir());
    assert_eq!(rig.entry(&app.join("target"))["state"], "ELIGIBLE");
    let shared = rig.reason(&app.join("node_modules"));
    assert_eq!(shared.as_deref(), Some("sweeper.shared_cache off"));
    let unowned = rig.reason(&other.join("node_modules"));
    assert_eq!(unowned.as_deref(), Some("ownership_unverified"));

    rig.set_switch("sweeper.cache", true);
    let on = rig.run();
    assert_eq!(
        (on["deleted"].clone(), on["failed"].clone()),
        (json!(1), json!(0)),
        "{on}"
    );
    assert!(!lab::exists(&app.join("target")));
    assert!(
        app.join("node_modules").is_dir(),
        "shared_cache OFF keeps it"
    );

    rig.set_switch("sweeper.shared_cache", true);
    let before = allocated(&app.join("node_modules"));
    let shared_on = rig.run();
    assert_eq!(shared_on["deleted"], json!(1), "{shared_on}");
    assert_eq!(shared_on["reclaimed_bytes"], json!(before), "{shared_on}");
    assert!(!lab::exists(&app.join("node_modules")));
    assert!(
        other.join("node_modules/pkg").is_dir(),
        "an unowned scope is never removed"
    );
    assert_eq!(rig.entry(&app.join("node_modules"))["state"], "VERIFIED");
}

/// SWP-015 (DoD: the master switches stop every destructive start, and the
/// restart verifier): `sweeper.scan_only`, `sweeper.enabled` OFF and the
/// paused Governor each leave an eligible cache in place with the gate
/// named. With all three restored, a delete interrupted in DELETING is
/// reconciled after a restart: the same object is revalidated and removed
/// to completion, and the row ends VERIFIED.
#[test]
fn swp_015_master_switches_block_every_delete_and_a_restart_resumes_an_interrupted_one() {
    let _serial = coordination::serial();
    let mut rig = Rig::start();
    let project = rig.folder("gated");
    rig.build(&project, &["target"]);
    rig.age_days(40);
    let target = project.join("target");
    let blocked = |rig: &Rig, gate: &str| {
        let result = rig.run();
        assert_eq!(result["deleted"], json!(0), "{gate}: {result}");
        assert_eq!(result["gate"], json!(gate), "{result}");
        assert!(target.is_dir(), "{gate}");
    };
    rig.set_switch("sweeper.scan_only", true);
    blocked(&rig, "scan only");
    rig.set_switch("sweeper.scan_only", false);
    rig.set_switch("sweeper.enabled", false);
    blocked(&rig, "sweeper off");
    rig.set_switch("sweeper.enabled", true);
    rig.text(&["daemon", "pause"]);
    blocked(&rig, "governor off");
    rig.text(&["daemon", "resume"]);
    assert_eq!(rig.delete_order(), Vec::<String>::new());
    assert_eq!(rig.entry(&target)["state"], "ELIGIBLE");

    rig.lab.daemon.stop();
    rig.sql_write(
        "UPDATE gc_operations SET state='DELETING',started_at=updated_at
         WHERE ledger_kind_gc='cache' AND state='ELIGIBLE'",
    );
    rig.restart();
    let result = rig.run();
    assert_eq!(result["deleted"], json!(1), "{result}");
    assert!(!lab::exists(&target));
    assert_eq!(rig.entry(&target)["state"], "VERIFIED");
}
