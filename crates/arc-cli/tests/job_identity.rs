//! Phase 4 traffic polish Lane A (task-2): TRF-020 coalescing and TRF-021
//! supersession through built `arcctl exec`, a real daemon, fixture git
//! repositories (`ARC_GIT_EXECUTABLE`) and the offline fixture test runner
//! (`job_identity/fixture.rs`). Contract:
//! `.arc-verify/phase-4-traffic-polish/contract.md`; notices and exit code
//! 75: `docs/managed-exec.md`.
//!
//! Every job, fingerprint, permit, decision, spool and replay is production
//! code; the tests only start callers, hold or open the runner's gate,
//! change the fixture tree and read the daemon's database.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "job_identity/fixture.rs"]
mod fixture;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use fixture::{exists, text, Scenario};
use policy_daemon::{eventually, Mode, PolicyDaemon};
use serde_json::json;
use std::process::{Output, Stdio};

/// The offline test runner of the wave-1 seam: records one line per start,
/// writes one known byte string to each stream and exits 17.
const CARGO: &str = "#!/bin/sh
echo start >> \"$HOME/starts\"
printf 'runner-stdout'
printf 'runner-stderr' >&2
exit 17
";

#[test]
fn seam_schema_20_and_a_lone_test_job_starts_its_own_child_once() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let applied = daemon.rows(
        "SELECT (SELECT count(*) FROM schema_migrations WHERE id='0020_traffic_polish') AS applied,
         (SELECT count(*) FROM sqlite_schema WHERE type='table' AND name IN
           ('job_fingerprints','job_coalesce_links','job_output_spools')) AS tables",
    );
    assert_eq!(applied[0], json!({"applied": 1, "tables": 3}));
    daemon.stub("cargo", CARGO);
    let output = daemon.arcctl(&["exec", "--", "cargo", "test"]);
    assert_eq!(output.status.code(), Some(17), "{output:?}");
    assert_eq!(output.stdout, b"runner-stdout");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("runner-stderr"),
        "{output:?}"
    );
    let starts = std::fs::read_to_string(daemon.home.join("starts")).unwrap();
    assert_eq!(starts, "start\n");
    let jobs = eventually(
        "the job's terminal state",
        || daemon.rows("SELECT job_class, state FROM jobs"),
        |rows| rows.len() == 1 && rows[0]["state"] == "FAILED",
    );
    assert_eq!(jobs[0]["job_class"], "TEST");
}

/// A twin and its joiner, both finished.
struct Joined {
    scenario: Scenario,
    twin_id: String,
    joiner_id: String,
    twin: Output,
    joiner: Output,
}

/// Start a twin that waits at its gate, start an identical joiner, observe
/// the link, then let the twin finish (after `before_release`).
fn join(tuning: Option<serde_json::Value>, before_release: impl FnOnce(&Scenario)) -> Joined {
    let scenario = Scenario::start(tuning);
    scenario.hold("test");
    let twin = scenario.exec("test", Stdio::null());
    scenario.await_starts(&["test"]);
    let twin_id = scenario.await_jobs_in("RUNNING", 1).remove(0);
    let joiner = scenario.exec("test", Stdio::null());
    let link = eventually(
        "the joiner's coalesce link",
        || scenario.rows("SELECT joiner_job_id, twin_job_id, state FROM job_coalesce_links"),
        |rows| rows.len() == 1,
    );
    assert_eq!(link[0]["twin_job_id"], twin_id.as_str());
    assert_eq!(link[0]["state"], "joined");
    let joiner_id = link[0]["joiner_job_id"].as_str().unwrap().to_owned();
    before_release(&scenario);
    scenario.open("test");
    let twin = twin.wait();
    let joiner = joiner.wait();
    Joined {
        scenario,
        twin_id,
        joiner_id,
        twin,
        joiner,
    }
}

fn fallback_notice(cause: &str, twin: &str) -> String {
    format!("JOIN_FALLBACK\nRunning this command itself: {cause}.\nReference: {twin}\n")
}

#[test]
fn joiner_replays_the_twins_stdout_stderr_and_exit_status() {
    let _serial = coordination::serial();
    let run = join(None, |_| ());
    assert_eq!(run.twin.status.code(), Some(17), "{:?}", run.twin);
    assert_eq!(run.twin.stdout, b"out:test\ndone-stdout");
    assert_eq!(run.twin.stderr, b"err:test\ndone-stderr");
    assert_eq!(run.joiner.status.code(), Some(17), "{:?}", run.joiner);
    assert_eq!(run.joiner.stdout, run.twin.stdout);
    let notice = format!(
        "JOINED\nSharing the result of an identical running command.\nReference: {}\n",
        run.twin_id
    );
    assert_eq!(text(&run.joiner.stderr), notice + "err:test\ndone-stderr");
    let scenario = &run.scenario;
    eventually(
        "the replayed link and the discarded spool",
        || {
            scenario.rows(
                "SELECT l.state, l.fallback_cause, s.state AS spool, s.overflowed, s.byte_count
                 FROM job_coalesce_links l JOIN job_output_spools s ON s.job_id=l.twin_job_id",
            )
        },
        |rows| {
            rows == &[
                json!({"state": "replayed", "fallback_cause": null, "spool": "discarded",
                "overflowed": 0, "byte_count": 40}),
            ]
        },
    );
    assert!(!exists(&scenario.spool_dir(&run.twin_id)));
    assert_eq!(scenario.reasons(&run.joiner_id), ["coalesced"]);
}

#[test]
fn joiner_starts_no_child_takes_no_permit_and_adds_no_learning_sample() {
    let _serial = coordination::serial();
    let run = join(None, |_| ());
    assert_eq!(run.joiner.status.code(), Some(17), "{:?}", run.joiner);
    let scenario = &run.scenario;
    // One runner start in total: the twin's.
    assert_eq!(scenario.starts(), ["test"]);
    let jobs = eventually(
        "both jobs' final rows",
        || {
            scenario.rows(
                "SELECT j.id, j.state, j.started_at IS NOT NULL AS started,
                   (SELECT count(*) FROM permits p WHERE p.job_id=j.id) AS permits,
                   (SELECT count(*) FROM job_meter_summaries m WHERE m.job_id=j.id
                      AND m.report_id IS NOT NULL) AS samples,
                   t.state AS traffic FROM jobs j JOIN traffic_entries t ON t.job_id=j.id
                 ORDER BY t.sequence",
            )
        },
        |rows| rows.len() == 2 && rows[0]["traffic"] == "COMPLETED" && rows[0]["samples"] == 1,
    );
    assert_eq!(jobs[0]["id"], run.twin_id.as_str());
    assert_eq!(jobs[0]["permits"], 1);
    assert_eq!(jobs[0]["started"], 1);
    assert_eq!(jobs[1]["id"], run.joiner_id.as_str());
    assert_eq!(jobs[1]["traffic"], "CANCELLED");
    assert_eq!(jobs[1]["permits"], 0);
    assert_eq!(jobs[1]["started"], 0);
    // A learning sample comes from a job's terminal Meter report (the
    // completion hook): the twin's one, none for the joiner.
    assert_eq!(jobs[0]["samples"], 1);
    assert_eq!(jobs[1]["samples"], 0);
}

#[test]
fn joiner_falls_back_once_when_the_source_tree_changed() {
    let _serial = coordination::serial();
    let run = join(None, Scenario::change_tree);
    assert_eq!(run.twin.status.code(), Some(17), "{:?}", run.twin);
    assert_eq!(run.joiner.status.code(), Some(17), "{:?}", run.joiner);
    assert_eq!(
        text(&run.joiner.stderr),
        fallback_notice("tree changed", &run.twin_id) + "err:test\ndone-stderr"
    );
    assert_eq!(run.joiner.stdout, b"out:test\ndone-stdout");
    assert_fell_back_once(&run, "tree_changed");
}

#[test]
fn joiner_falls_back_once_when_the_twins_spool_overflowed() {
    let _serial = coordination::serial();
    // The limit comes only from the explicit daemon tuning file.
    let run = join(Some(json!({"coalesce_spool_max_bytes": 8})), |_| ());
    // Forwarding continues past the limit: the twin's own streams are whole.
    assert_eq!(run.twin.stdout, b"out:test\ndone-stdout");
    assert_eq!(run.twin.stderr, b"err:test\ndone-stderr");
    assert_eq!(run.joiner.status.code(), Some(17), "{:?}", run.joiner);
    assert_eq!(
        text(&run.joiner.stderr),
        fallback_notice("spool full", &run.twin_id) + "err:test\ndone-stderr"
    );
    assert_fell_back_once(&run, "spool_full");
}

/// The joiner ran its own command under a new job: one more start, one
/// permit, a fallback link and a `cancelled` decision after `coalesced`.
fn assert_fell_back_once(run: &Joined, cause: &str) {
    let scenario = &run.scenario;
    assert_eq!(scenario.starts(), ["test", "test"]);
    let link = scenario.rows("SELECT state, fallback_cause FROM job_coalesce_links");
    assert_eq!(
        link,
        [json!({"state": "fallback", "fallback_cause": cause})]
    );
    assert_eq!(scenario.reasons(&run.joiner_id), ["coalesced", "cancelled"]);
    let jobs = eventually(
        "the fallback job's completion",
        || {
            scenario.rows(
                "SELECT t.job_id, t.state, (SELECT count(*) FROM permits p WHERE p.job_id=t.job_id)
                   AS permits FROM traffic_entries t ORDER BY t.sequence",
            )
        },
        |rows| rows.len() == 3 && rows[2]["state"] == "COMPLETED",
    );
    let permits: Vec<_> = jobs.iter().map(|row| row["permits"].clone()).collect();
    assert_eq!(permits, [json!(1), json!(0), json!(1)]);
    assert_eq!(jobs[1]["job_id"], run.joiner_id.as_str());
}

#[test]
fn a_tree_changed_fallback_never_supersedes_a_check_queued_for_the_current_tree() {
    let _serial = coordination::serial();
    let scenario = Scenario::start(None);
    scenario.hold("test");
    let twin = scenario.exec("test", Stdio::null());
    scenario.await_starts(&["test"]);
    let twin_id = scenario.await_jobs_in("RUNNING", 1).remove(0);
    let joiner = scenario.exec("test", Stdio::null());
    eventually(
        "the joiner's coalesce link",
        || scenario.rows("SELECT * FROM job_coalesce_links WHERE state='joined'"),
        |rows| rows.len() == 1,
    );
    // A blocker queued ahead keeps the current-tree check QUEUED while the
    // joiner falls back and enqueues its own job behind it.
    scenario.hold("test blocker");
    let blocker = scenario.exec("test blocker", Stdio::null());
    scenario.await_jobs_in("QUEUED", 1);
    scenario.change_tree();
    let current = scenario.exec("test", Stdio::null());
    let current_id = scenario.await_jobs_in("QUEUED", 2).remove(1);
    scenario.open("test");
    assert_eq!(twin.wait().status.code(), Some(17));
    scenario.await_starts(&["test", "test blocker"]);
    // twin, joiner, blocker, current check, then the joiner's fallback job.
    let entries = eventually(
        "the fallback job's enqueue",
        || scenario.rows("SELECT job_id, state FROM traffic_entries ORDER BY sequence"),
        |rows| rows.len() == 5,
    );
    assert_eq!(
        entries[3],
        json!({"job_id": current_id.as_str(), "state": "QUEUED"})
    );
    assert_eq!(entries[4]["state"], "QUEUED");
    // Only now may the current check be admitted, after a newer job exists.
    scenario.open("test blocker");
    assert_eq!(blocker.wait().status.code(), Some(17));
    let current = current.wait();
    assert_eq!(current.status.code(), Some(17), "{current:?}");
    assert!(!text(&current.stderr).contains("SUPERSEDED"), "{current:?}");
    let joiner = joiner.wait();
    assert_eq!(joiner.status.code(), Some(17), "{joiner:?}");
    let notice = fallback_notice("tree changed", &twin_id);
    assert!(text(&joiner.stderr).starts_with(&notice), "{joiner:?}");
    assert_eq!(scenario.starts(), ["test", "test blocker", "test", "test"]);
    assert!(!scenario
        .reasons(&current_id)
        .contains(&"superseded".to_owned()));
    let superseded = scenario.rows("SELECT * FROM policy_decisions WHERE reason_code='superseded'");
    assert!(superseded.is_empty(), "{superseded:?}");
}

#[test]
fn an_interrupted_joiner_releases_its_link_and_the_twins_spool() {
    let _serial = coordination::serial();
    let scenario = Scenario::start(None);
    scenario.hold("test");
    let twin = scenario.exec("test", Stdio::null());
    scenario.await_starts(&["test"]);
    let twin_id = scenario.await_jobs_in("RUNNING", 1).remove(0);
    let joiner = scenario.exec("test", Stdio::null());
    let link = eventually(
        "the joiner's coalesce link",
        || scenario.rows("SELECT joiner_job_id FROM job_coalesce_links WHERE state='joined'"),
        |rows| rows.len() == 1,
    );
    let joiner_id = link[0]["joiner_job_id"].as_str().unwrap().to_owned();
    joiner.interrupt();
    let joiner = joiner.wait();
    assert_ne!(joiner.status.code(), Some(17), "{joiner:?}");
    assert!(joiner.stdout.is_empty(), "{joiner:?}");
    assert!(
        text(&joiner.stderr).contains("NOT_STARTED\nExecution cancelled."),
        "{joiner:?}"
    );
    // Released before the twin ends: no link waits on the twin's spool.
    assert!(scenario.rows("SELECT * FROM job_coalesce_links").is_empty());
    assert_eq!(scenario.reasons(&joiner_id), ["coalesced", "cancelled"]);
    scenario.open("test");
    let twin = twin.wait();
    assert_eq!(twin.status.code(), Some(17), "{twin:?}");
    assert_eq!(twin.stdout, b"out:test\ndone-stdout");
    let spool = scenario.rows(&format!(
        "SELECT state FROM job_output_spools WHERE job_id='{twin_id}'"
    ));
    assert_eq!(spool, [json!({"state": "discarded"})]);
    assert!(!exists(&scenario.spool_dir(&twin_id)));
    assert_eq!(scenario.starts(), ["test"]);
}

#[test]
fn a_stdin_pipe_job_is_never_coalesced() {
    let _serial = coordination::serial();
    let scenario = Scenario::start(None);
    scenario.hold("test");
    let twin = scenario.exec("test", Stdio::null());
    scenario.await_starts(&["test"]);
    scenario.await_jobs_in("RUNNING", 1);
    let piped = scenario.exec("test", Stdio::piped());
    let queued = scenario.await_jobs_in("QUEUED", 1).remove(0);
    let fingerprint = scenario.rows(&format!(
        "SELECT coalescible_io, tree_head IS NOT NULL AS known FROM job_fingerprints
         WHERE job_id='{queued}'"
    ));
    assert_eq!(fingerprint, [json!({"coalescible_io": 0, "known": 1})]);
    scenario.open("test");
    assert_eq!(twin.wait().status.code(), Some(17));
    let piped = piped.wait();
    assert_eq!(piped.status.code(), Some(17), "{piped:?}");
    assert!(!text(&piped.stderr).contains("JOINED"), "{piped:?}");
    assert_eq!(scenario.starts(), ["test", "test"]);
    assert!(scenario.rows("SELECT * FROM job_coalesce_links").is_empty());
}

#[test]
fn a_queued_check_is_superseded_by_a_newer_source_tree() {
    let _serial = coordination::serial();
    let scenario = Scenario::start(None);
    scenario.hold("test blocker");
    let blocker = scenario.exec("test blocker", Stdio::null());
    scenario.await_starts(&["test blocker"]);
    let old = scenario.exec("test", Stdio::null());
    let old_id = scenario.await_jobs_in("QUEUED", 1).remove(0);
    scenario.change_tree();
    let newer = scenario.exec("test", Stdio::null());
    let old = old.wait();
    let newer_id = scenario.jobs_in("QUEUED").remove(0);
    assert_ne!(newer_id, old_id);
    assert_eq!(old.status.code(), Some(75), "{old:?}");
    assert!(old.stdout.is_empty(), "{old:?}");
    let notice = format!(
        "SUPERSEDED\nNot started; a newer command replaces this check. No test result.\n\
         Reference: {old_id}\nNewer: {newer_id}\n"
    );
    assert!(text(&old.stderr).ends_with(&notice), "{old:?}");
    assert_eq!(scenario.reasons(&old_id).last().unwrap(), "superseded");
    let entry = scenario.rows(&format!(
        "SELECT t.state, (SELECT count(*) FROM permits p WHERE p.job_id=t.job_id) AS permits
         FROM traffic_entries t WHERE t.job_id='{old_id}'"
    ));
    assert_eq!(entry, [json!({"state": "CANCELLED", "permits": 0})]);
    scenario.open("test blocker");
    assert_eq!(blocker.wait().status.code(), Some(17));
    assert_eq!(newer.wait().status.code(), Some(17));
    assert_eq!(scenario.starts(), ["test blocker", "test"]);
}

#[test]
fn a_running_check_is_never_superseded() {
    let _serial = coordination::serial();
    let scenario = Scenario::start(None);
    scenario.hold("test");
    let mut running = scenario.exec("test", Stdio::null());
    scenario.await_starts(&["test"]);
    let running_id = scenario.await_jobs_in("RUNNING", 1).remove(0);
    scenario.change_tree();
    let newer = scenario.exec("test", Stdio::null());
    let newer_id = scenario.await_jobs_in("QUEUED", 1).remove(0);
    // The newer job's own admission attempts ran while the older one runs.
    eventually(
        "the newer job's recorded wait",
        || scenario.reasons(&newer_id),
        |reasons| !reasons.is_empty(),
    );
    assert!(running.running());
    assert_eq!(
        scenario.jobs_in("RUNNING"),
        std::slice::from_ref(&running_id)
    );
    scenario.open("test");
    let running = running.wait();
    assert_eq!(running.status.code(), Some(17), "{running:?}");
    assert!(!text(&running.stderr).contains("SUPERSEDED"));
    assert_eq!(newer.wait().status.code(), Some(17));
    assert_eq!(scenario.starts(), ["test", "test"]);
    let superseded = scenario.rows("SELECT * FROM policy_decisions WHERE reason_code='superseded'");
    assert!(superseded.is_empty(), "{superseded:?}");
}

#[test]
fn a_queued_build_job_is_never_superseded() {
    let _serial = coordination::serial();
    let scenario = Scenario::start(None);
    scenario.hold("build -p blocker");
    let blocker = scenario.exec("build -p blocker", Stdio::null());
    scenario.await_starts(&["build -p blocker"]);
    let old = scenario.exec("build", Stdio::null());
    let old_id = scenario.await_jobs_in("QUEUED", 1).remove(0);
    scenario.change_tree();
    let newer = scenario.exec("build", Stdio::null());
    let queued = scenario.await_jobs_in("QUEUED", 2);
    assert_eq!(queued[0], old_id);
    scenario.open("build -p blocker");
    assert_eq!(blocker.wait().status.code(), Some(17));
    let old = old.wait();
    assert_eq!(old.status.code(), Some(17), "{old:?}");
    assert!(!text(&old.stderr).contains("SUPERSEDED"), "{old:?}");
    assert_eq!(newer.wait().status.code(), Some(17));
    assert_eq!(scenario.starts(), ["build -p blocker", "build", "build"]);
    let classes = scenario.rows("SELECT DISTINCT job_class FROM jobs");
    assert_eq!(classes, [json!({"job_class": "BUILD"})]);
    let superseded = scenario.rows("SELECT * FROM policy_decisions WHERE reason_code='superseded'");
    assert!(superseded.is_empty(), "{superseded:?}");
}
