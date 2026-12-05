//! Lane C, the shared GC safety path (SAFE-010, SAFE-012, NFR-026, MET-019,
//! MET-030, SWP-020): built `arcctl` against a real resident daemon through
//! the existing Worktree, browser, process, project and Docker paths.
//! Lane-owned target (conversation-cache contract); the contract ships one
//! seam test on existing behaviour and Lane C adds its named tests here and
//! under `sweep_safety/`.
//!
//! Faults come only from test-owned state: the fixture `git` named by
//! `ARC_GIT_PATH` (`sweep_safety/rig.rs`), directory modes, a removed `.git`
//! marker, a swapped directory, and the offline docker stub. Ages are
//! fixture timestamps; the tool bound is the limits file's
//! `tool_timeout_ms`; every wait is on observed state.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "sweep_safety/docker.rs"]
mod docker;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "sweep_project/lab.rs"]
mod lab;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_safety/rig.rs"]
mod rig;
#[path = "sweep_docker/stub.rs"]
mod stub;
#[allow(dead_code)] // the Docker target's shared helpers; one test uses a subset
#[path = "sweep_docker/support.rs"]
mod support;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use rig::Rig;
use serde_json::{json, Value};
use std::fs;
use sweep_daemon::SweepDaemon;

const SKIPPED: &str = "gc.skipped.protected";
const RECLAIMED: &str = "gc.reclaimed.allocated_bytes";

/// Contract seam: with `sweeper.scan_only` ON, a run of every
/// ownership-proven kind (the new `conversation` and `cache` included)
/// passes the existing owned gate as record-only: it reports `scan_only`
/// and the `scan only` gate and deletes nothing.
#[test]
fn seam_scan_only_gates_every_owned_kind_run_as_record_only() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let set = daemon.arcctl(&["switch", "set", "sweeper.scan_only", "on"]);
    assert!(set.status.success(), "{set:?}");
    for kind in ["worktree", "browser", "process", "conversation", "cache"] {
        let run: Value = daemon.json(&["sweep", "run", "--now", "--kind", kind]);
        assert_eq!(run["kind"], kind, "{run}");
        let result = &run["result"];
        assert_eq!(result["scan_only"], true, "{kind}: {run}");
        assert_eq!(result["gate"], "scan only", "{kind}: {run}");
        assert_eq!(result["deleted"], 0, "{kind}: {run}");
    }
}

/// SAFE-010 item 1, ADR-008 item 1, SAFE-012 item 1: the safety validator's
/// `git` crashes, then hangs past its bound: each attempt ends FAILED with
/// the validator's code, deletes nothing and keeps the Worktree listed.
/// The next pass re-runs every check on current state (its own numbered
/// `gc.candidate.revalidated` record, not the earlier result); once the
/// tool works again the same Worktree is removed.
#[test]
fn safe_010_safe_012_crashing_or_hanging_git_fails_the_delete_and_a_retry_rechecks() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let wt = rig.agent_worktree("wts", "agent-crash");
    rig.age(&wt, 9);
    rig.fault(Some("crash"));
    let first = rig.run();
    assert_eq!(
        (first["deleted"].clone(), first["failed"].clone()),
        (json!(0), json!(1)),
        "{first}"
    );
    assert!(wt.join("build/out.bin").is_file() && rig.listed(&wt));
    let entry = rig.entry(&wt);
    assert_eq!(entry["state"], "FAILED", "{entry}");
    assert_eq!(entry["error_code"], "VALIDATOR_TOOL_CRASHED", "{entry}");

    rig.fault(Some("hang"));
    let second = rig.run();
    assert_eq!(second["failed"], json!(1), "{second}");
    assert_eq!(rig.entry(&wt)["error_code"], "VALIDATOR_TOOL_TIMEOUT");
    assert!(wt.join("build/out.bin").is_file() && rig.listed(&wt));
    assert!(
        !rig.audit(&wt).iter().any(|e| e == "gc.delete.started"),
        "{:?}",
        rig.audit(&wt)
    );

    rig.fault(None);
    let third = rig.run();
    assert_eq!(third["deleted"], json!(1), "{third}");
    assert!(!lab::exists(&wt) && !rig.listed(&wt));
    assert_eq!(
        rig.decisions(&wt),
        [
            "1|fail|VALIDATOR_TOOL_CRASHED",
            "2|fail|VALIDATOR_TOOL_TIMEOUT",
            "3|proceed|"
        ]
    );
    assert_eq!(rig.entry(&wt)["state"], "VERIFIED");
}

/// SAFE-010 item 2, ADR-008 item 1: after the claim, one Worktree's path
/// becomes unreadable (permission denied on its parent) and another loses
/// its `.git` identity marker. Neither is treated as safe: both end FAILED
/// with the validator's code, nothing is removed and every byte is kept.
#[test]
fn safe_010_unreadable_state_and_missing_identity_fail_closed() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let locked = rig.agent_worktree("locked", "agent-locked");
    let bare = rig.agent_worktree("wts", "agent-bare");
    for wt in [&locked, &bare] {
        rig.age(wt, 9);
    }
    let run = rig.run_to_barrier();
    let marker = fs::read(bare.join(".git")).unwrap();
    fs::remove_file(bare.join(".git")).unwrap();
    let guard = rig::Mode::lock(locked.parent().unwrap());
    let result = rig.release(run);
    drop(guard);
    assert_eq!(
        (result["deleted"].clone(), result["failed"].clone()),
        (json!(0), json!(2)),
        "{result}"
    );
    assert_eq!(rig.entry(&locked)["error_code"], "VALIDATOR_UNREADABLE");
    assert_eq!(rig.entry(&bare)["error_code"], "VALIDATOR_IDENTITY_MISSING");
    assert!(locked.join("build/out.bin").is_file() && rig.listed(&locked));
    assert!(bare.join("build/out.bin").is_file() && rig.listed(&bare));
    for wt in [&locked, &bare] {
        assert_eq!(rig.entry(wt)["state"], "FAILED");
        assert!(!rig.audit(wt).iter().any(|e| e == "gc.delete.started"));
    }
    assert_eq!(rig.decisions(&locked), ["1|fail|VALIDATOR_UNREADABLE"]);
    assert_eq!(rig.decisions(&bare), ["1|fail|VALIDATOR_IDENTITY_MISSING"]);
    fs::write(bare.join(".git"), marker).unwrap();
}

/// NFR-026 items 1-2, SAFE-012 item 2: the same policy and state record the
/// same decision on every pass (a protected user Worktree keeps its reason;
/// a failing validator records the same code each attempt). Then, after
/// the claim, the Worktree's directory is swapped for another object: the
/// decision flips to `cancel` (`path changed`) and neither the replacement
/// nor the moved original is deleted.
#[test]
fn nfr_026_same_state_same_decision_and_a_changed_identity_cancels() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let wt = rig.agent_worktree("wts", "agent-same");
    let mine = rig.user_worktree("mine");
    rig.age(&wt, 9);
    rig.age(&mine, 400);
    rig.fault(Some("crash"));
    let mut outcomes = Vec::new();
    for _ in 0..2 {
        let result = rig.run();
        outcomes.push((
            result["failed"].clone(),
            result["protected"].clone(),
            rig.entry(&wt)["error_code"].clone(),
            rig.entry(&mine)["protection_reason"].clone(),
        ));
    }
    assert!(outcomes.windows(2).all(|w| w[0] == w[1]), "{outcomes:?}");
    assert_eq!(outcomes[0].2, "VALIDATOR_TOOL_CRASHED", "{outcomes:?}");
    assert_eq!(outcomes[0].3, "ownership_unverified", "{outcomes:?}");
    let same: Vec<String> = rig
        .decisions(&wt)
        .iter()
        .map(|d| d.split_once('|').unwrap().1.to_owned())
        .collect();
    assert_eq!(same, ["fail|VALIDATOR_TOOL_CRASHED"; 2]);

    rig.fault(None);
    let run = rig.run_to_barrier();
    let moved = wt.with_file_name("agent-same.moved");
    fs::rename(&wt, &moved).unwrap();
    fs::create_dir(&wt).unwrap();
    fs::write(wt.join("keep.txt"), b"another object").unwrap();
    let result = rig.release(run);
    assert_eq!(result["deleted"], json!(0), "{result}");
    assert_eq!(rig.decisions(&wt).last().unwrap(), "3|cancel|path changed");
    assert_eq!(rig.entry(&wt)["protection_reason"], "path changed");
    assert_eq!(fs::read(wt.join("keep.txt")).unwrap(), b"another object");
    assert!(moved.join("build/out.bin").is_file());
}

/// MET-030 items 1-2, SWP-013 item 3: each protected skip (unverified
/// owner, main worktree, active process, too recent) writes one
/// `gc.candidate.protected` row with its reason and increments
/// `gc.skipped.protected` by one; the proceeding delete in the same pass
/// writes none and adds nothing, on every pass.
#[test]
fn met_030_each_protected_skip_counts_once_and_a_proceeding_delete_does_not() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let gone = rig.agent_worktree("wts", "agent-gone");
    let busy = rig.agent_worktree("wts", "agent-busy");
    let young = rig.agent_worktree("wts", "agent-young");
    let mine = rig.user_worktree("mine");
    for (wt, days) in [(&gone, 9), (&busy, 9), (&young, 2), (&mine, 400)] {
        rig.age(wt, days);
    }
    let _holder = lab::Holder::cwd(&busy, rig.home());
    assert_eq!(rig.metric(SKIPPED), 0);
    let result = rig.run();
    assert_eq!(
        (result["deleted"].clone(), result["protected"].clone()),
        (json!(1), json!(4)),
        "{result}"
    );
    assert_eq!(rig.metric(SKIPPED), 4);
    let reasons = rig.sql(
        "SELECT json_extract(payload_redacted_json,'$.reason') FROM audit_events
         WHERE event_type='gc.candidate.protected' ORDER BY 1",
    );
    assert_eq!(
        reasons,
        "active process\nmain worktree\nownership_unverified\ntoo recent\n"
    );
    assert!(!rig
        .audit(&gone)
        .iter()
        .any(|e| e == "gc.candidate.protected"));
    assert_eq!(rig.audit(&gone).last().unwrap(), "gc.delete.completed");
    let again = rig.run();
    assert_eq!(again["deleted"], json!(0), "{again}");
    assert_eq!(
        rig.metric(SKIPPED),
        4 + again["protected"].as_u64().unwrap()
    );
}

/// MET-019 items 1-2, SWP-020 items 1-2, SWP-013 item 1: a real delete
/// records its measured before/after allocated bytes in the delete audit
/// row and `gc.reclaimed.allocated_bytes`; its history line shows the
/// measured amount with no estimate label. A scan-only and a switch-OFF
/// candidate add nothing to the metric and show only an expected size,
/// labelled Estimated.
#[test]
fn met_019_swp_020_measured_real_deletes_count_and_scan_only_candidates_do_not() {
    let _serial = coordination::serial();
    let rig = Rig::start();
    let gone = rig.agent_worktree("wts", "agent-measured");
    rig.age(&gone, 9);
    let before = rig::allocated(&[&gone, &rig::admin(&gone)]);
    let result = rig.run();
    assert_eq!(result["deleted"], json!(1), "{result}");
    assert_eq!(result["reclaimed_bytes"], json!(before), "{result}");
    assert_eq!(rig.metric(RECLAIMED), before);
    let audit = rig.sql(&format!(
        "SELECT json_extract(a.payload_redacted_json,'$.measured.before_allocated')||'|'||
                json_extract(a.payload_redacted_json,'$.measured.after_allocated')||'|'||
                json_extract(a.payload_redacted_json,'$.reclaimed_bytes')||'|'||g.gc_reason
         FROM audit_events a JOIN gc_operations g ON a.entity_id=g.id
         JOIN resource_objects r ON r.id=g.resource_id
         WHERE r.canonical_path='{}' AND a.event_type='gc.delete.completed'",
        gone.display()
    ));
    assert_eq!(
        audit,
        format!(
            "{before}|0|{before}|abandoned agent worktree: owner session ended, inactive 7+ days\n"
        )
    );
    let line = rig.line(&gone);
    assert!(
        line.contains(&format!("reclaimed {before} bytes · Permanent removal")),
        "{line}"
    );
    assert!(!line.to_lowercase().contains("estimate"), "{line}");

    let kept = rig.agent_worktree("wts", "agent-kept");
    rig.age(&kept, 9);
    rig.set_switch("sweeper.scan_only", true);
    let scan_only = rig.run();
    assert_eq!(
        (scan_only["scan_only"].clone(), scan_only["deleted"].clone()),
        (json!(true), json!(0)),
        "{scan_only}"
    );
    rig.set_switch("sweeper.scan_only", false);
    rig.set_switch("sweeper.worktrees", false);
    let off = rig.run();
    assert_eq!(off["deleted"], json!(0), "{off}");
    assert!(kept.join("build/out.bin").is_file());
    assert_eq!(rig.metric(RECLAIMED), before, "scan-only adds nothing");
    let entry = rig.entry(&kept);
    let expected = entry["estimated_bytes"].as_u64().unwrap();
    assert!(entry.get("reclaimed_bytes").is_none(), "{entry}");
    assert!(
        rig.line(&kept)
            .ends_with(&format!(" · about {expected} bytes · Estimated")),
        "{}",
        rig.line(&kept)
    );
    let text = rig.text(&["sweep", "metrics"]);
    assert!(
        text.contains(&format!(
            "{RECLAIMED}: {before} allocated bytes reclaimed (measured)"
        )),
        "{text}"
    );
}

/// SAFE-012 item 3: a crash leaves two Worktree deletes DELETING; after the
/// restart, before the next pass, one Worktree is swapped for another
/// object. That pass's restart verifier re-examines each earlier transaction
/// against current file state: the swapped one is never touched (`path
/// changed`), the unchanged one re-runs every validator check (a `resumed`
/// `proceed` record) before its removal completes.
#[test]
fn safe_012_restart_retry_reexamines_the_transaction_and_file_state() {
    let _serial = coordination::serial();
    let mut rig = Rig::start();
    let same = rig.agent_worktree("wts", "agent-resume");
    let swapped = rig.agent_worktree("wts", "agent-swap");
    for wt in [&same, &swapped] {
        rig.age(wt, 9);
    }
    rig.set_switch("sweeper.scan_only", true);
    assert_eq!(rig.run()["deleted"], json!(0));
    rig.set_switch("sweeper.scan_only", false);
    let rows = [&same, &swapped].map(|wt| rig.entry(wt)["state"].clone());
    assert_eq!(rows, [json!("ELIGIBLE"), json!("ELIGIBLE")]);
    rig.restart_after(
        "UPDATE gc_operations SET state='DELETING',started_at=updated_at
         WHERE ledger_kind_ext='worktree' AND state='ELIGIBLE'",
    );
    let moved = swapped.with_file_name("agent-swap.moved");
    fs::rename(&swapped, &moved).unwrap();
    fs::create_dir(&swapped).unwrap();
    fs::write(swapped.join("keep.txt"), b"another object").unwrap();
    let result = rig.run();
    assert_eq!(result["deleted"], json!(1), "{result}");
    assert!(!lab::exists(&same) && !rig.listed(&same));
    assert_eq!(rig.entry(&same)["state"], "VERIFIED");
    let resumed = rig.sql(&format!(
        "SELECT json_extract(a.payload_redacted_json,'$.decision')||'|'||
                json_extract(a.payload_redacted_json,'$.resumed')
         FROM audit_events a JOIN gc_operations g ON a.entity_id=g.id
         JOIN resource_objects r ON r.id=g.resource_id
         WHERE r.canonical_path='{}' AND a.event_type='gc.candidate.revalidated'",
        same.display()
    ));
    assert_eq!(resumed, "proceed|1\n");
    assert_eq!(rig.entry(&swapped)["protection_reason"], "path changed");
    assert_eq!(
        fs::read(swapped.join("keep.txt")).unwrap(),
        b"another object"
    );
    assert!(moved.join("build/out.bin").is_file());
}
