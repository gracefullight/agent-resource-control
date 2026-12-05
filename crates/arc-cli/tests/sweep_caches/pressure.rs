//! Lane B, Disk Pressure, ranking, throttling and incremental rescans
//! (SWP-016, SWP-019, SWP-023, R-020; switch row `sweeper.disk_pressure`).
//! Low free space is simulated only by the internal threshold: the limits
//! file sets it above any volume's free bytes ([`ALWAYS_LOW`]).
use crate::{
    child_watchdog, coordination, lab,
    rig::{suffix, Rig, ALWAYS_LOW},
};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Stdio};

/// The removal order (delete starts) as masked-path suffixes.
fn order(rig: &Rig) -> Vec<String> {
    rig.delete_order()
        .into_iter()
        .map(|masked| {
            let parts: Vec<&str> = masked.rsplitn(3, '/').collect();
            format!("/{}/{}", parts[1], parts[0])
        })
        .collect()
}

fn suffixes(paths: &[&Path]) -> Vec<String> {
    paths.iter().map(|p| suffix(p)).collect()
}

fn count(lines: &[Value], event: &str, key: &str, value: &Value) -> usize {
    lines
        .iter()
        .filter(|l| l["event"] == event && &l[key] == value)
        .count()
}

/// SWP-023 items 1-2: under Disk Pressure eligible caches are removed by
/// rebuild cost, then use frequency (tracked runs that used them), then
/// path, never in their creation order; the cheapest candidate held open by
/// another process is not eligible, stays out of the order and keeps every
/// byte.
#[test]
fn swp_023_ranking_follows_rebuild_cost_and_use_and_never_admits_an_unsafe_candidate() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    // Creation order: heavy output, much-used test cache, once-used one.
    let heavy = rig.folder("rank-a").join("target");
    rig.build(heavy.parent().unwrap(), &["target"]);
    let used = rig.folder("rank-b").join(".pytest_cache");
    for make in [&[".pytest_cache"][..], &[], &[]] {
        rig.build(used.parent().unwrap(), make);
    }
    let once = rig.folder("rank-c").join(".pytest_cache");
    rig.build(once.parent().unwrap(), &[".pytest_cache"]);
    let held = rig.folder("rank-0").join("coverage");
    rig.build(held.parent().unwrap(), &["coverage"]);
    let blob = fs::read_dir(&held).unwrap().next().unwrap().unwrap().path();
    let marker = rig.daemon().fixture.root.join("held-open");
    let _holder = lab::Holder::open(&blob, &marker);
    rig.age_days(40);
    rig.set_limits(&format!(r#"{{"disk_pressure_free_bytes": {ALWAYS_LOW}}}"#));

    let result = rig.run();
    assert_eq!(result["deleted"], json!(3), "{result}");
    assert_eq!(order(&rig), suffixes(&[&once, &used, &heavy]));
    assert!(held.is_dir() && blob.is_file());
    assert_eq!(rig.reason(&held).as_deref(), Some("open file"));
    let planned = rig.events("order");
    let last = planned.last().unwrap();
    assert_eq!(last["pressure"], json!(true), "{last}");
    assert_eq!(last["order"].as_array().unwrap().len(), 3, "{last}");
    let records = rig.sql(
        "SELECT a.catalogue_class||'|'||a.use_count||'|'||a.rebuild_cost||'|'||a.reproducible
         FROM artifact_records a JOIN resource_objects r ON r.id=a.resource_id
         WHERE r.canonical_path LIKE '%/rank-b/.pytest_cache'",
    );
    assert_eq!(records, "build_output|3|1|1\n");
}

/// SWP-016 items 1-2, switch row `sweeper.disk_pressure`: with the switch
/// OFF, low free space starts no pass ahead of the schedule (ticks stay
/// idle) and a pass plans the creation order; with it ON the next tick
/// starts a background pass at once, removes in the ranked order and
/// records the trigger `low disk` on the pass and the history line, never
/// the threshold.
#[test]
fn swp_016_low_disk_starts_an_early_ranked_pass_and_with_the_switch_off_the_order_is_unchanged() {
    let _serial = coordination::serial();
    let rig = Rig::cadence_aged(40);
    rig.set_switch("sweeper.disk_pressure", false);
    rig.set_limits(&format!(r#"{{"disk_pressure_free_bytes": {ALWAYS_LOW}}}"#));
    // Creation order: the heavy output first, then the light test cache.
    let heavy = rig.folder("p-a").join("target");
    rig.build(heavy.parent().unwrap(), &["target"]);
    let light = rig.folder("p-b").join(".pytest_cache");
    rig.build(light.parent().unwrap(), &[".pytest_cache"]);
    let idle = json!("idle");
    let seen = count(&rig.trace(), "tick", "decision", &idle);
    rig.wait_trace("three idle ticks under low disk", |t| {
        count(t, "tick", "decision", &idle) >= seen + 3
    });
    assert!(heavy.is_dir() && light.is_dir(), "no early pass");
    assert_eq!(
        count(&rig.trace(), "tick", "decision", &json!("low disk")),
        0
    );
    // The order a pass takes with the switch OFF, recorded without deleting.
    rig.set_switch("sweeper.scan_only", true);
    let off = rig.run();
    assert_eq!(
        (off["deleted"].clone(), off["gate"].clone()),
        (json!(0), json!("scan only"))
    );
    let planned = rig.events("order");
    let last = planned.last().unwrap();
    assert_eq!(last["pressure"], json!(false), "{last}");
    assert_eq!(
        last["order"],
        json!(["~/p-a/target", "~/p-b/.pytest_cache"]),
        "{last}"
    );

    rig.set_switch("sweeper.scan_only", false);
    rig.set_switch("sweeper.disk_pressure", true);
    rig.wait_trace("an early low-disk pass removed both", |t| {
        t.iter()
            .any(|l| l["event"] == "pass" && l["trigger"] == "low disk" && l["deleted"] == json!(2))
    });
    assert!(!lab::exists(&heavy) && !lab::exists(&light));
    assert_eq!(
        order(&rig),
        suffixes(&[&light, &heavy]),
        "ranked: the test cache before the heavy output"
    );
    let pass = rig
        .events("pass")
        .into_iter()
        .find(|l| l["trigger"] == "low disk" && l["deleted"] == json!(2))
        .unwrap();
    assert_eq!(pass["background"], json!(true), "{pass}");
    let entry = rig.entry(&heavy);
    let evidence = entry["last_activity_evidence"].as_str().unwrap();
    assert!(evidence.ends_with("· trigger: low disk"), "{entry}");
    let history = rig.text(&["sweep", "history", "--kind", "cache"]);
    assert!(history.contains("trigger: low disk"), "{history}");
    assert!(!history.contains(&ALWAYS_LOW.to_string()), "{history}");
}

/// SWP-019 items 1-2, R-020 item 2: a background cache pass runs its own
/// discovery and removal at the thread's background priority (kernel state
/// 1, where a foreground `sweep run` reads 0); while a foreground Traffic job is QUEUED
/// behind a running build it records a yield and removes nothing; once the
/// queue drains it proceeds, and its I/O budget stops each pass at the
/// next unit boundary (at most one removal per pass here).
#[test]
fn swp_019_r_020_background_pass_yields_to_a_queued_foreground_job_and_keeps_its_budget() {
    let _serial = coordination::serial();
    let rig = Rig::cadence_aged(40);
    let a = rig.folder("y-a").join("target");
    rig.build(a.parent().unwrap(), &["target"]);
    let b = rig.folder("y-b").join(".pytest_cache");
    rig.build(b.parent().unwrap(), &[".pytest_cache"]);

    // A running build holds the only Build permit; a second one waits.
    let root = rig.daemon().fixture.root.clone();
    let (ready, release) = (root.join("hold-ready"), root.join("hold-release"));
    let hold = rig.folder("y-hold");
    let mut holder = rig.build_command(
        &hold,
        &[],
        &[("HOLD_READY", &ready), ("HOLD_UNTIL", &release)],
    );
    holder.stderr(Stdio::null());
    let mut holder = child_watchdog::Owned::spawn(&mut holder).unwrap();
    lab::wait("the holder has its permit", &mut || ready.exists());
    let mut queued = rig.build_command(&rig.folder("y-queued"), &[], &[]);
    queued.stderr(Stdio::null());
    let mut queued = child_watchdog::Owned::spawn(&mut queued).unwrap();
    lab::wait("a foreground build is QUEUED", &mut || {
        rig.sql("SELECT count(*) FROM traffic_entries WHERE state='QUEUED'") == "1\n"
    });

    rig.set_limits(&format!(
        r#"{{"disk_pressure_free_bytes": {ALWAYS_LOW}, "pass_io_budget_entries": 3}}"#
    ));
    let queued_reason = json!("foreground job queued");
    rig.wait_trace("a recorded yield to the queued job", |t| {
        count(t, "yield", "reason", &queued_reason) > 0
    });
    assert!(a.is_dir() && b.is_dir(), "nothing removed while it waits");
    assert_eq!(rig.delete_order(), Vec::<String>::new());

    fs::write(&release, "").unwrap();
    assert!(holder.wait("permit holder").unwrap().success());
    assert!(queued.wait("queued build").unwrap().success());
    lab::wait("both caches removed", &mut || {
        !lab::exists(&a) && !lab::exists(&b)
    });
    rig.wait_trace("the removing passes recorded", |t| {
        t.iter()
            .filter(|l| l["event"] == "pass" && l["background"] == json!(true))
            .filter_map(|l| l["deleted"].as_u64())
            .sum::<u64>()
            >= 2
    });
    let trace = rig.trace();
    let passes: Vec<&Value> = trace
        .iter()
        .filter(|l| l["event"] == "pass" && l["background"] == json!(true))
        .collect();
    let removed: Vec<&&Value> = passes
        .iter()
        .filter(|l| l["deleted"].as_u64().unwrap() > 0)
        .collect();
    assert_eq!(removed.len(), 2, "one removal per pass: {passes:?}");
    assert!(
        passes.iter().all(|l| l["deleted"].as_u64().unwrap() <= 1),
        "{passes:?}"
    );
    assert!(
        count(&trace, "yield", "reason", &json!("budget")) > 0,
        "{trace:?}"
    );
    // Low priority of the cache pass itself: the kernel state its own
    // discovery and removal threads reported, never another kind's line.
    assert!(
        removed.iter().all(|l| l["priority"] == json!(1)),
        "{removed:?}"
    );
    assert!(
        passes
            .iter()
            .all(|l| l["priority"].is_null() || l["priority"] == json!(1)),
        "{passes:?}"
    );
    // The same reading for a foreground `sweep run` is 0, so it can fail.
    let run = rig.run();
    assert_eq!(run["deleted"], json!(0), "{run}");
    let last = rig
        .events("pass")
        .into_iter()
        .rfind(|l| l["trigger"] == "run")
        .unwrap();
    assert_eq!(last["background"], json!(false), "{last}");
    assert_eq!(last["priority"], json!(0), "{last}");
}

/// R-020 item 1: a repeated scan reuses the recorded inventory instead of
/// walking every cache again; after a new tracked run in one folder only
/// that folder's cache is walked.
#[test]
fn r_020_repeated_scans_reuse_the_inventory_and_rewalk_only_a_changed_scope() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let a = rig.folder("inc-a");
    rig.build(&a, &["target"]);
    let b = rig.folder("inc-b");
    rig.build(&b, &["target"]);
    let walks = |rig: &Rig| {
        let scans: Vec<Value> = rig
            .events("pass")
            .into_iter()
            .filter(|l| l["mode"] == "scan")
            .collect();
        let last = scans.last().unwrap();
        (
            last["walked"].as_u64().unwrap(),
            last["reused"].as_u64().unwrap(),
        )
    };
    assert_eq!(rig.scan()["candidates"], json!(2));
    assert_eq!(walks(&rig), (2, 0));
    assert_eq!(rig.scan()["candidates"], json!(2));
    assert_eq!(walks(&rig), (0, 2));
    let inventory = rig.inventory();
    assert!(
        inventory.contains("/inc-a/target") && inventory.contains("/inc-b/target"),
        "{inventory}"
    );
    rig.build(&a, &[]);
    assert_eq!(rig.scan()["candidates"], json!(2));
    assert_eq!(walks(&rig), (1, 1));
}
