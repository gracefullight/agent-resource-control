//! Lane A, the Worktree Janitor (`sweeper.worktrees`, sweep kind `worktree`):
//! built `arcctl` against a real resident daemon. Lane-owned target
//! (owned-resources contract); the contract ships one seam test on existing
//! behaviour and Lane A adds its named tests here and under
//! `sweep_worktrees/`.
//!
//! Each named test starts its own daemon with an explicit `ARC_GIT_PATH`,
//! builds a fixture repository under the temporary HOME, makes agent
//! Worktrees through built `arcctl exec -- git worktree add` (a PROVEN
//! managed birth) and user Worktrees through plain `git`, and ages them
//! with fixture timestamps. No test waits on time.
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
#[path = "sweep_worktrees/rig.rs"]
mod rig;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use rig::Rig;
use serde_json::{json, Value};
use std::fs;
use sweep_daemon::SweepDaemon;

const KEY: &str = "sweeper.worktrees";

/// Contract seam: the kind's switch is registered default ON on the
/// existing `policy.set_switch` route, each change appends exactly one
/// `policy.changed` row, a no-op set appends none, and `--kind worktree`
/// is accepted by `sweep scan` with one `{kind, result}` line.
#[test]
fn seam_worktree_switch_round_trips_with_one_policy_changed_row_per_change() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let read = daemon.json(&["switch", "get", KEY]);
    assert_eq!(read, json!({"key": KEY, "enabled": true, "revision": 0}));
    assert!(rig::changes(&daemon.fixture.database, KEY).is_empty());

    let off = daemon.arcctl(&["switch", "set", KEY, "off"]);
    assert!(off.status.success(), "{off:?}");
    assert_eq!(
        SweepDaemon::stdout(&off),
        format!("{KEY} off · revision 1\n")
    );
    let again = daemon.arcctl(&["switch", "set", KEY, "off"]);
    assert!(again.status.success(), "{again:?}");
    let on = daemon.arcctl(&["switch", "set", KEY, "on"]);
    assert!(on.status.success(), "{on:?}");
    let read = daemon.json(&["switch", "get", KEY]);
    assert_eq!(
        (read["enabled"].clone(), read["revision"].clone()),
        (json!(true), json!(2))
    );
    assert_eq!(
        rig::changes(&daemon.fixture.database, KEY),
        [
            json!({"before": 1, "after": 0}),
            json!({"before": 0, "after": 1}),
        ]
    );

    let scan = daemon.arcctl(&["sweep", "scan", "--kind", "worktree", "--json"]);
    assert!(scan.status.success(), "{scan:?}");
    let lines: Vec<Value> = SweepDaemon::stdout(&scan)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["kind"], "worktree", "{lines:?}");
}

const MAIN: &str = "main worktree";
const UNVERIFIED: &str = "ownership_unverified";
const FOOTPRINT: &str = "worktree.disk.footprint_bytes";
const REMOVED: &str = "gc.worktree.removed";

/// AT-SWP-05 (SWP-009 1, SWP-010 1-3, SAFE-004 2, SAFE-005 2, DEC-016 1,
/// ADR-007 1, R-009 1): an agent-born, finished, unreferenced Worktree
/// inactive 9 days, with an uncommitted and two untracked files, is removed
/// by one forced `git worktree remove`; its directory and list entry are
/// gone, the measured reclaimed allocated bytes and the reason are recorded
/// with `gc.*` audit rows, and the main worktree keeps every byte.
#[test]
fn at_swp_05_owned_finished_dirty_worktree_is_removed_with_measured_bytes_and_audit_rows() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let wt = rig.agent_worktree("agent-a");
    let admin = rig::admin(&wt);
    rig.dirty(&wt);
    rig.age(&wt, 9);
    let main_before = rig::snapshot(&rig.repo.join("src"));
    let readme = fs::read(rig.repo.join("README.md")).unwrap();
    // The birth is the managed route's PROVEN record of this object.
    let birth = rig.sql(&format!(
        "SELECT b.source,b.ownership_level,r.resource_type FROM resource_births b
         JOIN resource_objects r ON r.id=b.resource_id WHERE r.canonical_path='{}'",
        wt.display()
    ));
    assert_eq!(birth, "exec|PROVEN|git_worktree\n");

    let scan = rig.scan();
    assert_eq!(scan["state"], "observed", "{scan}");
    assert_eq!(
        (scan["candidates"].clone(), scan["protected"].clone()),
        (json!(2), json!(1))
    );
    let inventory = rig.text(&["sweep", "inventory", "--kind", "worktree"]);
    assert!(
        inventory.contains(
            "ELIGIBLE · worktree · 1 uncommitted, 2 untracked files · removed permanently · ~/wts/agent-a"
        ),
        "{inventory}"
    );
    assert!(
        inventory.contains("protected: main worktree"),
        "{inventory}"
    );

    let before = rig::allocated(&[&wt, &admin]);
    assert!(before >= 64 * 1024, "{before}");
    let result = rig.run();
    assert_eq!(
        (result["deleted"].clone(), result["failed"].clone()),
        (json!(1), json!(0)),
        "{result}"
    );
    assert_eq!(result["reclaimed_bytes"], json!(before), "{result}");
    assert!(!lab::exists(&wt) && !lab::exists(&admin));
    assert!(!rig.listed(&wt) && rig.listed(&rig.repo));
    assert_eq!(rig::snapshot(&rig.repo.join("src")), main_before);
    assert_eq!(fs::read(rig.repo.join("README.md")).unwrap(), readme);

    let entry = rig.entry(&wt);
    assert_eq!(entry["state"], "VERIFIED", "{entry}");
    assert_eq!(entry["reclaimed_bytes"], json!(before), "{entry}");
    let ledger = rig.sql(&format!(
        "SELECT g.gc_reason,g.ownership_evidence,g.reclaimed_allocated_bytes FROM gc_operations g
         JOIN resource_objects r ON r.id=g.resource_id WHERE r.canonical_path='{}'",
        wt.display()
    ));
    assert_eq!(
        ledger,
        format!(
            "abandoned agent worktree: owner session ended, inactive 7+ days|managed birth via exec: git worktree add|{before}\n"
        )
    );
    let audit = rig.sql(&format!(
        "SELECT a.event_type,a.entity_id=g.id,COALESCE(json_extract(a.payload_redacted_json,'$.reclaimed_bytes'),'')
         FROM audit_events a JOIN gc_operations g ON a.entity_id=g.id
         JOIN resource_objects r ON r.id=g.resource_id
         WHERE r.canonical_path='{}' AND a.event_type LIKE 'gc.%' ORDER BY a.rowid",
        wt.display()
    ));
    let lines: Vec<&str> = audit.lines().collect();
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.starts_with("gc.delete.started|1|"))
            .count(),
        1,
        "{audit}"
    );
    assert_eq!(
        lines.last().copied(),
        Some(format!("gc.delete.completed|1|{before}").as_str()),
        "{audit}"
    );
    assert!(lines[0].starts_with("gc.candidate.found|1|"), "{audit}");
    let history = rig.text(&["sweep", "history", "--kind", "worktree"]);
    assert!(
        history.contains(&format!("· ~/wts/agent-a · last activity: tree mtime · reclaimed {before} bytes · Permanent removal")),
        "{history}"
    );
}

/// AT-SWP-06 (SWP-009 2, SAFE-005 1, DEC-016 2, ADR-007 2, R-009 2): an
/// old, dirty Worktree the user made with plain `git` in the same
/// repository has no managed birth; it is recorded `ownership_unverified`
/// and kept while an agent Worktree beside it is removed.
#[test]
fn at_swp_06_user_made_worktree_is_kept_as_ownership_unverified() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let agent = rig.agent_worktree("agent-b");
    let mine = rig.user_worktree("mine");
    rig.dirty(&mine);
    let kept = rig::snapshot(&mine);
    rig.age(&agent, 9);
    rig.age(&mine, 400);
    let result = rig.run();
    assert_eq!(result["deleted"], json!(1), "{result}");
    assert!(!lab::exists(&agent));
    assert!(lab::exists(&mine) && rig.listed(&mine));
    assert_eq!(rig::snapshot(&mine), kept);
    assert_eq!(rig.reason(&mine).as_deref(), Some(UNVERIFIED));
    assert_eq!(rig.entry(&mine)["state"], "DISCOVERED");
    let inventory = rig.text(&["sweep", "inventory", "--kind", "worktree"]);
    assert!(
        inventory.contains("DISCOVERED · worktree · linked worktree · ~/wts/mine · protected: ownership_unverified"),
        "{inventory}"
    );
    // A second pass keeps it: nothing ages it into a candidate.
    assert_eq!(rig.run()["deleted"], json!(0));
    assert!(lab::exists(&mine));
}

/// AT-SWP-07 (SWP-011 1-2, SAFE-004 1, R-009 2): the main worktree, unused
/// for ten years, is protected `main worktree` and keeps every file byte for
/// byte with every sweeper switch ON, with each OFF, and with scan-only ON,
/// while an agent Worktree of the same repository is removed.
#[test]
fn at_swp_07_main_worktree_is_kept_byte_for_byte_under_every_switch_state() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let agent = rig.agent_worktree("agent-c");
    lab::write(&rig.repo.join("target/build.bin"), 128 * 1024);
    lab::age(&rig.repo, 3650);
    rig.age(&agent, 3650);
    let files = |rig: &Rig| {
        let mut all = rig::snapshot(&rig.repo);
        all.retain(|path, _| !path.starts_with(rig.repo.join(".git/worktrees")));
        all
    };
    let before = files(&rig);
    assert!(before.len() > 5, "{}", before.len());
    // Each sweeper switch OFF (scan-only ON), and the Governor master
    // switch OFF (`daemon pause`), each followed by its restore.
    let states: [(&[&str], &[&str]); 4] = [
        (
            &["switch", "set", "sweeper.worktrees", "off"],
            &["switch", "set", "sweeper.worktrees", "on"],
        ),
        (
            &["switch", "set", "sweeper.scan_only", "on"],
            &["switch", "set", "sweeper.scan_only", "off"],
        ),
        (
            &["switch", "set", "sweeper.enabled", "off"],
            &["switch", "set", "sweeper.enabled", "on"],
        ),
        (&["daemon", "pause"], &["daemon", "resume"]),
    ];
    for (set, restore) in states {
        rig.text(set);
        let result = rig.run();
        assert_eq!(result["deleted"], json!(0), "{set:?}: {result}");
        assert!(result["gate"].is_string(), "{set:?}: {result}");
        assert!(lab::exists(&agent), "{set:?}");
        assert_eq!(files(&rig), before, "{set:?}");
        rig.text(restore);
    }
    // Every switch ON: the agent Worktree goes, the main worktree stays.
    let result = rig.run();
    assert_eq!(result["deleted"], json!(1), "{result}");
    assert!(!lab::exists(&agent));
    assert_eq!(files(&rig), before);
    assert_eq!(rig.reason(&rig.repo).as_deref(), Some(MAIN));
    assert_eq!(rig.entry(&rig.repo)["catalogue_class"], MAIN);
    assert_eq!(rig.run()["deleted"], json!(0));
    assert_eq!(files(&rig), before);
}

/// AT-SWP-09 (SWP-012 1 and 3, SAFE-006 1-2, R-011 1): after the scan and
/// claim, one candidate's path is swapped for another directory, another's
/// for a symlink to the original tree, and a third gains another session's
/// lease. The revalidation immediately before the delete sees another
/// canonical identity (and the new lease) and cancels all three: nothing is
/// removed, the symlink is not followed, the swapped rows read `path
/// changed` and the leased one `shared lease`.
#[test]
fn at_swp_09_path_swapped_after_scan_is_not_deleted_and_a_symlink_is_not_followed() {
    let _serial = coordination::serial();
    let rig = Rig::with_barrier();
    let swapped = rig.agent_worktree("agent-d");
    let linked = rig.agent_worktree("agent-e");
    let leased = rig.agent_worktree("agent-l");
    for wt in [&swapped, &linked, &leased] {
        rig.dirty(wt);
        rig.age(wt, 9);
    }
    let run = rig::run_to_barrier(&rig);
    let moved = swapped.with_file_name("agent-d.moved");
    fs::rename(&swapped, &moved).unwrap();
    fs::create_dir(&swapped).unwrap();
    fs::write(swapped.join("keep.txt"), b"another object").unwrap();
    let original = linked.with_file_name("agent-e.moved");
    fs::rename(&linked, &original).unwrap();
    std::os::unix::fs::symlink(&original, &linked).unwrap();
    let kept = rig::snapshot(&original);
    rig.sql_write(&format!(
        "INSERT INTO resource_leases(id,resource_id,process_identity,acquired_at,last_heartbeat_at,state)
         SELECT 'session:late',id,'late-session',1,1,'ACTIVE' FROM resource_objects
         WHERE canonical_path='{}'",
        leased.display()
    ));
    fs::write(
        rig.barrier
            .as_ref()
            .unwrap()
            .join("worktree-delete.release"),
        b"",
    )
    .unwrap();
    let output = run.join().unwrap();
    assert!(output.status.success(), "{output:?}");
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["result"]["deleted"], json!(0), "{result}");
    assert_eq!(result["result"]["protected"], json!(4), "{result}");
    assert!(lab::exists(&leased) && rig.listed(&leased));
    assert_eq!(rig.reason(&leased).as_deref(), Some("shared lease"));
    assert_eq!(
        fs::read(swapped.join("keep.txt")).unwrap(),
        b"another object"
    );
    assert!(moved.join(".git").is_file());
    assert!(fs::symlink_metadata(&linked)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(rig::snapshot(&original), kept);
    for wt in [&swapped, &linked] {
        let entry = rig.entry(wt);
        assert_eq!(entry["state"], "FAILED", "{entry}");
        assert_eq!(entry["protection_reason"], "path changed", "{entry}");
    }
}

/// SWP-009 3: an agent Worktree last active 6 days ago is kept `too
/// recent`; at 8 days the same Worktree is removed.
#[test]
fn younger_than_seven_days_worktree_is_kept() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let wt = rig.agent_worktree("agent-f");
    rig.dirty(&wt);
    rig.age(&wt, 6);
    assert_eq!(rig.run()["deleted"], json!(0));
    assert!(lab::exists(&wt) && rig.listed(&wt));
    assert_eq!(rig.reason(&wt).as_deref(), Some("too recent"));
    rig.age(&wt, 8);
    assert_eq!(rig.run()["deleted"], json!(1));
    assert!(!lab::exists(&wt));
}

/// SRS 12.9 check 5: a live process whose cwd is inside an old agent
/// Worktree protects it (`active process`); once that process is gone the
/// Worktree is removed.
#[test]
fn live_cwd_holder_protects_the_worktree() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let wt = rig.agent_worktree("agent-g");
    fs::create_dir_all(wt.join("src/deep")).unwrap();
    rig.age(&wt, 9);
    let holder = lab::Holder::cwd(&wt.join("src/deep"), rig.home());
    assert_eq!(rig.run()["deleted"], json!(0));
    assert!(lab::exists(&wt));
    assert_eq!(rig.reason(&wt).as_deref(), Some("active process"));
    drop(holder);
    assert_eq!(rig.run()["deleted"], json!(1));
    assert!(!lab::exists(&wt));
}

/// SRS 12.9 check 6: another session's lease on an old agent Worktree keeps
/// it (`shared lease`) after the owner session's lease has ended; once that
/// lease ends too, the Worktree is removed.
#[test]
fn second_lease_protects_the_worktree() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let wt = rig.agent_worktree("agent-h");
    rig.age(&wt, 9);
    rig.sql_write(&format!(
        "INSERT INTO resource_leases(id,resource_id,process_identity,acquired_at,last_heartbeat_at,state)
         SELECT 'session:other',id,'other-session',1,1,'ACTIVE' FROM resource_objects
         WHERE canonical_path='{}'",
        wt.display()
    ));
    assert_eq!(rig.run()["deleted"], json!(0));
    assert!(lab::exists(&wt));
    assert_eq!(rig.reason(&wt).as_deref(), Some("shared lease"));
    let leases = rig.sql(&format!(
        "SELECT substr(l.id,1,6),l.state FROM resource_leases l JOIN resource_objects r
         ON r.id=l.resource_id WHERE r.canonical_path='{}' ORDER BY l.id",
        wt.display()
    ));
    assert_eq!(leases, "birth:|ENDED\nsessio|ACTIVE\n");
    rig.sql_write("UPDATE resource_leases SET state='ENDED' WHERE id='session:other'");
    assert_eq!(rig.run()["deleted"], json!(1));
    assert!(!lab::exists(&wt));
}

/// Scan-only ON, then `sweeper.worktrees` OFF: the eligible agent Worktree
/// is recorded with its measured size, listed by `sweep scan` and
/// `sweep inventory`, and nothing is deleted; with both back it is removed.
#[test]
fn scan_only_and_switch_off_record_candidates_and_delete_nothing() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let wt = rig.agent_worktree("agent-i");
    rig.dirty(&wt);
    rig.age(&wt, 9);
    rig.set_switch("sweeper.scan_only", true);
    let result = rig.run();
    assert_eq!(
        (
            result["deleted"].clone(),
            result["scan_only"].clone(),
            result["gate"].clone()
        ),
        (json!(0), json!(true), json!("scan only")),
        "{result}"
    );
    assert!(lab::exists(&wt) && rig.listed(&wt));
    let scan = rig.scan();
    assert_eq!(scan["candidates"], json!(2), "{scan}");
    let inventory = rig.json(&["sweep", "inventory", "--kind", "worktree"]);
    let entry = inventory["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["masked_path"] == "~/wts/agent-i")
        .cloned()
        .unwrap_or_else(|| panic!("{inventory}"));
    assert_eq!(entry["state"], "ELIGIBLE", "{entry}");
    let bytes = entry["estimated_bytes"].as_u64().unwrap();
    assert!(bytes >= 64 * 1024, "{entry}");
    let inventory = rig.text(&["sweep", "inventory", "--kind", "worktree"]);
    assert!(
        inventory.contains(&format!(
            "ELIGIBLE · worktree · 1 uncommitted, 2 untracked files · removed permanently · ~/wts/agent-i · about {bytes} bytes"
        )),
        "{inventory}"
    );
    rig.set_switch("sweeper.scan_only", false);
    rig.set_switch("sweeper.worktrees", false);
    let result = rig.run();
    assert_eq!(
        (result["deleted"].clone(), result["gate"].clone()),
        (json!(0), json!("sweeper.worktrees off")),
        "{result}"
    );
    assert!(lab::exists(&wt) && rig.listed(&wt));
    assert_eq!(rig.entry(&wt)["state"], "ELIGIBLE");
    rig.set_switch("sweeper.worktrees", true);
    assert_eq!(rig.run()["deleted"], json!(1));
    assert!(!lab::exists(&wt));
}

/// MET-011: `worktree.disk.footprint_bytes` is the allocated bytes of the
/// agent Worktrees (a 64 MiB sparse file adds only its allocated blocks; a
/// user Worktree and the main worktree add nothing). MET-021:
/// `gc.worktree.removed` counts once per reclaimed Worktree, never for a
/// protected one.
#[test]
fn metrics_report_allocated_bytes_apart_from_logical_size_and_count_each_removal_once() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let a = rig.agent_worktree("agent-j");
    let b = rig.agent_worktree("agent-k");
    let user = rig.user_worktree("user-big");
    let sparse = fs::File::create(a.join("sparse.bin")).unwrap();
    sparse.set_len(64 << 20).unwrap();
    drop(sparse);
    lab::write(&a.join("dense.bin"), 256 * 1024);
    lab::write(&user.join("big.bin"), 1 << 20);
    rig.age(&a, 9);
    rig.age(&user, 9);
    assert_eq!(rig.metric(REMOVED), 0);
    rig.scan();
    let (admin_a, admin_b) = (rig::admin(&a), rig::admin(&b));
    let owned = rig::allocated(&[&a, &admin_a]) + rig::allocated(&[&b, &admin_b]);
    let footprint = rig.metric(FOOTPRINT);
    assert_eq!(footprint, owned);
    assert!((256 * 1024..64 << 20).contains(&footprint), "{footprint}");

    let result = rig.run();
    assert_eq!(result["deleted"], json!(1), "{result}");
    assert!(!lab::exists(&a) && lab::exists(&b) && lab::exists(&user));
    assert_eq!(rig.metric(REMOVED), 1);
    assert_eq!(rig.metric(FOOTPRINT), rig::allocated(&[&b, &admin_b]));
    assert_eq!(rig.run()["deleted"], json!(0));
    assert_eq!(rig.metric(REMOVED), 1);
    rig.age(&b, 9);
    assert_eq!(rig.run()["deleted"], json!(1));
    assert_eq!(rig.metric(REMOVED), 2);
    assert_eq!(rig.metric(FOOTPRINT), 0);
    assert!(lab::exists(&user));
}
