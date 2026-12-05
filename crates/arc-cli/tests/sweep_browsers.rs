//! Lane B, the Agent-Owned Browser Reaper (`sweeper.browsers`, sweep kind `browser`):
//! built `arcctl` against a real resident daemon. Lane-owned target
//! (owned-resources contract); the contract ships one seam test on existing
//! behaviour and Lane B adds its named tests here, with the offline browser
//! stubs and readers under `sweep_browsers/`. No real browser, Playwright
//! or network is used.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_browsers/policy.rs"]
mod policy;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
// Lane B's named tests run on macOS: a profile is proven created by its
// command only where the start token is wall time (birth-time proof), and
// the open-file check is native there; elsewhere nothing is ever deleted.
#[cfg(target_os = "macos")]
#[path = "sweep_browsers/crash.rs"]
mod crash;
#[cfg(target_os = "macos")]
#[path = "sweep_browsers/lab.rs"]
mod lab;

#[cfg(target_os = "macos")]
use crash::crash_at_barrier;
#[cfg(target_os = "macos")]
use lab::{alive, assert_files, lock_pid, Lab, ARTIFACT_FILES, PROFILE_FILES};
use policy::{changes, KEY};
use serde_json::{json, Value};
#[cfg(target_os = "macos")]
use std::fs;
use sweep_daemon::SweepDaemon;

/// Contract seam: the kind's switch is registered default ON on the
/// existing `policy.set_switch` route, each change appends exactly one
/// `policy.changed` row, a no-op set appends none, and `--kind browser`
/// is accepted by `sweep scan` with one `{kind, result}` line.
#[test]
fn seam_browser_switch_round_trips_with_one_policy_changed_row_per_change() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let read = daemon.json(&["switch", "get", KEY]);
    assert_eq!(read, json!({"key": KEY, "enabled": true, "revision": 0}));
    assert!(changes(&daemon.fixture.database).is_empty());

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
        changes(&daemon.fixture.database),
        [
            json!({"before": 1, "after": 0}),
            json!({"before": 0, "after": 1}),
        ]
    );

    let scan = daemon.arcctl(&["sweep", "scan", "--kind", "browser", "--json"]);
    assert!(scan.status.success(), "{scan:?}");
    let lines: Vec<Value> = SweepDaemon::stdout(&scan)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["kind"], "browser", "{lines:?}");
}

/// AT-SWP-03, SWP-008, SAFE-003, DEC-017 item 2, R-008, MET-012, MET-022, MET-030 item 1: a running
/// default-profile Chrome (no `--user-data-dir`) and an agent command that names the personal root
/// as its `--user-data-dir` leave the personal profile and its cookies byte for byte. It is never
/// recorded as an agent birth, is listed only as protected `personal browser profile` (class
/// `personal`, never `agent-owned`) and is never deleted, while an agent profile beside it is. A
/// reused folder no command created (no dedicated provenance) is UNKNOWN, `unverified` and
/// `ownership_unverified`. The scan adds exactly one to `gc.skipped.protected` for each of these
/// two protected skips. `browser.profile.footprint_bytes` counts the agent profile only (the
/// personal profile and the reused folder add nothing) and `gc.browser.removed` counts its one
/// verified removal, never the personal.
#[cfg(target_os = "macos")]
#[test]
fn at_swp_03_personal_profile_and_cookies_are_kept_never_agent_owned_nor_in_metrics() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let mut chrome = lab.personal_browser();
    let root = lab.home.join("Library/Application Support/Google/Chrome");
    let cookies = root.join("Default/Cookies");
    assert_eq!(fs::read(&cookies).unwrap(), b"personal-cookies");
    assert!(
        lock_pid(&root).is_some_and(alive),
        "the personal browser runs"
    );
    let large = vec![7u8; 1 << 20];
    fs::write(root.join("Default/History"), &large).unwrap();

    // An agent pointing a browser at the personal root is not a birth.
    lab.browser(&[Lab::profile_arg(&root)]);
    assert_eq!(lab.births(), 0, "a personal root is never an agent birth");
    // A reused folder no command created has no dedicated provenance.
    let reused = lab.existing_directory("user-folder", 1 << 19);
    lab.browser(&[Lab::profile_arg(&reused)]);
    let agent = lab.path("agent-profile");
    lab.browser(&[Lab::profile_arg(&agent)]);
    assert_eq!(lab.births(), 2, "the reuse and the agent profile");

    assert_eq!(lab.skipped_protected(), 0);
    lab.ok(&["sweep", "scan", "--kind", "browser"]);
    assert_eq!(lab.skipped_protected(), 2);
    let entry = lab
        .entry("Google/Chrome")
        .expect("the personal root is listed");
    assert_eq!(entry["catalogue_class"], "personal", "{entry}");
    assert_eq!(
        entry["resource_type"], "personal_browser_profile",
        "{entry}"
    );
    assert_eq!(
        entry["protection_reason"], "personal browser profile",
        "{entry}"
    );
    assert_eq!(entry["estimated_bytes"], Value::Null, "{entry}");
    let unverified = lab
        .entry("user-folder")
        .expect("the reused folder is listed");
    assert_eq!(
        (
            &unverified["protection_reason"],
            &unverified["catalogue_class"]
        ),
        (&json!("ownership_unverified"), &json!("unverified")),
        "{unverified}"
    );
    assert_eq!(lab.ledger(&reused)["level"], "UNKNOWN");
    let inventory = lab.inventory();
    let agents: Vec<&Value> = inventory["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["catalogue_class"] == "agent-owned")
        .collect();
    assert_eq!(agents.len(), 1, "{inventory}");
    assert!(agents[0]["masked_path"]
        .as_str()
        .unwrap()
        .ends_with("agent-profile"));
    let agent_bytes = agents[0]["estimated_bytes"].as_u64().unwrap();
    let text = lab.ok(&["sweep", "inventory", "--kind", "browser"]);
    assert!(text.contains("personal browser profile"), "{text}");
    let metrics = lab.metrics();
    assert_eq!(
        metrics["browser.profile.footprint_bytes"].as_u64(),
        Some(agent_bytes),
        "{metrics}"
    );
    assert!(
        agent_bytes < 1 << 19,
        "neither the personal megabyte nor the reused folder is counted: {metrics}"
    );
    assert_eq!(metrics.get("gc.browser.removed"), None, "{metrics}");

    let result = lab.deletes(1);
    assert_eq!(result["deleted"], 1, "only the agent profile: {result}");
    assert!(!agent.exists());
    assert_eq!(fs::read(&cookies).unwrap(), b"personal-cookies");
    assert_eq!(fs::read(root.join("Default/History")).unwrap(), large);
    assert_eq!(
        fs::read(reused.join("Default/Cookies")).unwrap(),
        b"user-cookies"
    );
    assert_eq!(
        fs::read(root.join("Local State")).unwrap(),
        br#"{"profile":{}}"#
    );
    let personal = lab.ledger(&root);
    assert_eq!(
        personal["protection_reason"], "personal browser profile",
        "{personal}"
    );
    let deletes = lab.audit(personal["id"].as_str().unwrap());
    assert!(
        deletes
            .iter()
            .all(|a| a["event_type"] != "gc.delete.started"),
        "{deletes:?}"
    );
    let metrics = lab.metrics();
    assert_eq!(metrics["gc.browser.removed"], 1, "{metrics}");
    assert_eq!(
        metrics.get("browser.profile.footprint_bytes"),
        None,
        "{metrics}"
    );
    assert_eq!(lab.run()["deleted"], 0);
    assert_eq!(lab.metrics()["gc.browser.removed"], 1, "counted once");

    fs::write(lab.home.join("stop-personal"), b"").unwrap();
    child_watchdog::wait_child(&mut chrome.child, "personal browser").unwrap();
}

/// AT-SWP-04, SWP-007 items 1-3, SWP-022 item 3, DEC-017 item 1: a verified
/// agent profile whose sessions ended still has its orphan browser holding
/// the live lock. The orphan is terminated through its wrapper (the frozen
/// termination interface) while the profile exists (TERM marker, wrapper
/// outcome SIGNALED 15), the profile is re-checked, and the whole profile
/// (cookies, Local Storage, IndexedDB,
/// cache) and the session's trace, video and HAR are removed, verified,
/// with measured reclaimed bytes and `gc.*` audit rows.
#[cfg(target_os = "macos")]
#[test]
fn at_swp_04_orphan_terminated_then_profile_and_session_artifacts_removed() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let profile = lab.path("playwright-profile");
    let output = lab.path("playwright-output");
    lab.browser(&[
        Lab::profile_arg(&profile),
        format!("--output-dir={}", output.display()),
        "--save-trace".into(),
        "--save-video=800x600".into(),
    ]);
    assert_eq!(lab.births(), 2, "the profile and the artifact directory");
    let stray = lab.orphan(&profile);
    let orphan = stray.pid;
    assert!(alive(orphan), "the orphan browser holds the live lock");
    assert_files(&profile, &PROFILE_FILES);
    assert_files(&output, &ARTIFACT_FILES);
    let identity = Lab::identity(&profile);
    let result = lab.deletes(1);
    assert_eq!(result["deleted"], 1, "{result}");
    let reclaimed = result["reclaimed_bytes"].as_u64().unwrap();
    assert!(reclaimed >= 16 * 4096, "measured allocated bytes: {result}");
    // SIGTERM reached the orphan while its profile still existed, and its
    // wrapper recorded the child's death by that signal.
    let marker = fs::read_to_string(lab.path("playwright-profile.term"));
    assert_eq!(marker.unwrap(), "present\n", "terminated before removal");
    let outcome = Lab::until("the wrapper's outcome", || lab.child_outcome(orphan));
    assert_eq!(outcome, json!({"outcome_kind": "SIGNALED", "signal": 15}));
    assert!(!alive(orphan));
    assert!(
        !profile.exists() && !output.exists(),
        "profile and artifacts removed"
    );

    let row = lab.verified_row(&profile, &identity);
    assert_eq!(row["reclaimed"].as_u64(), Some(reclaimed), "{row}");
    let audit = lab.audit(row["id"].as_str().unwrap());
    let events: Vec<&str> = audit
        .iter()
        .map(|a| a["event_type"].as_str().unwrap())
        .collect();
    assert!(
        events.ends_with(&["gc.delete.started", "gc.delete.completed"]),
        "{audit:?}"
    );
    let completed = audit.last().unwrap();
    assert_eq!(completed["kind"], "browser", "{completed}");
    assert_eq!(
        completed["reclaimed"].as_u64(),
        Some(reclaimed),
        "{completed}"
    );
    assert_eq!(
        completed["id"].as_str().map(str::len),
        Some(32),
        "audit id: {completed}"
    );
    let history = lab.daemon.json(&["sweep", "history", "--kind", "browser"]);
    assert_eq!(history["entries"][0]["state"], "VERIFIED", "{history}");
}

/// AT-SWP-13, SWP-022 items 1 and 3, SAFE-002 item 2: two sessions share
/// one dedicated profile and one ends; it is kept (`shared lease`) while the
/// other session's lease is active and becomes a candidate when it ends.
#[cfg(target_os = "macos")]
#[test]
fn at_swp_13_shared_profile_is_kept_while_the_other_lease_is_active() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let profile = lab.path("shared-profile");
    lab.browser(&[Lab::profile_arg(&profile)]);
    let mut other = lab.live_session_browser(&[Lab::profile_arg(&profile)]);
    let holders = lab.query(
        "SELECT count(DISTINCT process_identity) AS n FROM resource_leases WHERE id LIKE 'birth:%'",
    );
    assert_eq!(holders, [json!({"n": 2})], "one lease per session");

    let result = lab.run();
    assert_eq!(
        (result["deleted"].clone(), result["protected"].clone()),
        (json!(0), json!(1))
    );
    assert_files(&profile, &PROFILE_FILES);
    let entry = lab.entry("shared-profile").unwrap();
    assert_eq!(entry["protection_reason"], "shared lease", "{entry}");

    drop(other.child.stdin.take());
    child_watchdog::wait_child(&mut other.child, "session B").unwrap();
    let result = lab.deletes(1);
    assert_eq!(result["deleted"], 1, "{result}");
    assert!(!profile.exists());
}

/// SWP-021 item 1, AT-SWP-04 ("no live browser"): a created agent profile
/// whose sessions ended, but whose `SingletonLock` a live browser started
/// outside ARC holds (no birth, lease or wrapper), is kept `locked` with
/// every file and that browser is never signalled. Once it exits the lock
/// names a dead PID and the re-check lets the profile go.
#[cfg(target_os = "macos")]
#[test]
fn live_singleton_lock_of_an_unowned_browser_keeps_the_profile_locked() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let profile = lab.path("locked-profile");
    lab.browser(&[Lab::profile_arg(&profile)]);
    let mut browser = lab.unregistered_browser(&profile);
    let pid = i32::try_from(browser.child.id()).unwrap();

    let result = lab.run();
    assert_eq!(
        (result["deleted"].clone(), result["protected"].clone()),
        (json!(0), json!(1)),
        "{result}"
    );
    assert_files(&profile, &PROFILE_FILES);
    let entry = lab.entry("locked-profile").unwrap();
    assert_eq!(entry["protection_reason"], "locked", "{entry}");
    assert!(alive(pid) && !lab.path("locked-profile.term").exists());

    // SAFETY: a plain signal to this test's own child.
    unsafe { libc::kill(pid, libc::SIGTERM) };
    child_watchdog::wait_child(&mut browser.child, "unowned browser").unwrap();
    assert_eq!(lock_pid(&profile), Some(pid), "a lock naming a dead PID");
    lab.deletes(1);
    assert!(!profile.exists());
}

/// SWP-021 item 2, SWP-022 item 2, SAFE-006 (browser): a `SingletonLock`
/// left by a dead PID never settles the delete alone. While a live process
/// holds a profile file open the profile is kept (`open file`); after it
/// closes, the identity and holder re-check lets the profile go.
#[cfg(target_os = "macos")]
#[test]
fn dead_pid_singleton_lock_is_settled_by_identity_recheck_not_the_lock_alone() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let profile = lab.path("stale-lock-profile");
    lab.browser(&[Lab::profile_arg(&profile)]);
    let dead = lock_pid(&profile).unwrap();
    assert!(!alive(dead), "the lock names a dead PID");

    let mut holder = lab.holder(&profile.join("Default/Cookies"));
    let result = lab.run();
    assert_eq!(
        (result["deleted"].clone(), result["protected"].clone()),
        (json!(0), json!(1))
    );
    assert_files(&profile, &PROFILE_FILES);
    assert_eq!(
        lab.entry("stale-lock-profile").unwrap()["protection_reason"],
        "open file"
    );

    drop(holder.child.stdin.take());
    child_watchdog::wait_child(&mut holder.child, "open-file holder").unwrap();
    let result = lab.deletes(1);
    assert_eq!(result["deleted"], 1, "{result}");
    assert!(!profile.exists());
    assert_eq!(lab.ledger(&profile)["state"], "VERIFIED");
}

/// AT-SWP-11 (browser), SWP-020 item 2: with `sweeper.scan_only` ON, or
/// `sweeper.browsers` OFF, the candidate is recorded with an estimated size
/// and listed, and nothing is deleted; with both cleared it is removed.
#[cfg(target_os = "macos")]
#[test]
fn scan_only_and_switch_off_record_estimated_candidates_and_delete_nothing() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let profile = lab.path("scan-only-profile");
    lab.browser(&[Lab::profile_arg(&profile)]);

    lab.switch("sweeper.scan_only", true);
    let result = lab.run();
    assert_eq!(
        (result["deleted"].clone(), result["scan_only"].clone()),
        (json!(0), json!(true))
    );
    let scan = lab.ok(&["sweep", "scan", "--kind", "browser", "--json"]);
    let scan: Value = serde_json::from_str(scan.trim()).unwrap();
    assert_eq!(scan["result"]["candidates"], 1, "{scan}");
    let entry = lab.entry("scan-only-profile").unwrap();
    assert_eq!(
        (entry["state"].clone(), entry["estimated"].clone()),
        (json!("ELIGIBLE"), json!(true))
    );
    assert!(
        entry["estimated_bytes"].as_u64().unwrap() >= 16 * 4096,
        "{entry}"
    );
    assert_files(&profile, &PROFILE_FILES);

    lab.switch("sweeper.scan_only", false);
    lab.switch(KEY, false);
    let result = lab.run();
    assert_eq!(result["deleted"], 0, "{result}");
    let entry = lab.entry("scan-only-profile").unwrap();
    assert_eq!(
        entry["protection_reason"], "sweeper.browsers off",
        "{entry}"
    );
    assert_files(&profile, &PROFILE_FILES);
    let deletes = lab.query("SELECT 1 FROM audit_events WHERE event_type='gc.delete.started'");
    assert!(deletes.is_empty(), "{deletes:?}");

    lab.switch(KEY, true);
    lab.deletes(1);
    assert!(!profile.exists());
}

/// AT-SWP-10, SWP-018 items 1-2, SAFE-006 (browser): the daemon is killed
/// at the observed `browser-delete` barrier with a profile in DELETING and
/// restarted. A target replaced by another directory is recorded
/// (`path changed`) and not deleted further; an unchanged target finishes.
#[cfg(target_os = "macos")]
#[test]
fn at_swp_10_crash_in_deleting_resumes_unchanged_and_records_replaced_targets() {
    let _serial = coordination::serial();
    let barrier = SweepDaemon::prepare();
    let gate = barrier.fixture.root.join("barrier");
    fs::create_dir(&gate).unwrap();
    let mut lab = Lab::with(barrier.with_env("ARC_SWEEP_START_BARRIER", &gate));
    let replaced = lab.path("a-profile");
    let unchanged = lab.path("b-profile");
    for profile in [&replaced, &unchanged] {
        lab.browser(&[Lab::profile_arg(profile)]);
    }
    let reached = gate.join("browser-delete.reached");

    // Crash 1: the first profile is DELETING at the barrier.
    crash_at_barrier(&mut lab, &reached, &replaced);
    fs::rename(&replaced, lab.path("a-profile.moved")).unwrap();
    fs::create_dir(&replaced).unwrap();
    fs::write(replaced.join("user-file"), b"keep").unwrap();

    // Crash 2: recovery records the replaced target, then the second
    // profile reaches the barrier.
    lab.daemon = std::mem::replace(&mut lab.daemon, SweepDaemon::prepare()).start();
    crash_at_barrier(&mut lab, &reached, &unchanged);
    // Recorded FAILED by the verifier, then re-listed protected by discovery.
    let first = lab.ledger(&replaced);
    assert!(
        ["FAILED", "DISCOVERED"].contains(&first["state"].as_str().unwrap()),
        "{first}"
    );
    assert_eq!(first["protection_reason"], "path changed", "{first}");

    // Restart without the barrier: the unchanged target finishes.
    lab.daemon
        .env
        .retain(|(name, _)| name != "ARC_SWEEP_START_BARRIER");
    lab.daemon = std::mem::replace(&mut lab.daemon, SweepDaemon::prepare()).start();
    lab.run();
    let second = lab.ledger(&unchanged);
    assert_eq!(second["state"], "VERIFIED", "{second}");
    assert!(
        second["reclaimed"].as_u64().unwrap() >= 16 * 4096,
        "{second}"
    );
    assert!(!unchanged.exists());
    assert_eq!(fs::read(replaced.join("user-file")).unwrap(), b"keep");
    assert_files(&lab.path("a-profile.moved"), &PROFILE_FILES);
    let first_id = first["id"].as_str().unwrap();
    let audit = lab.audit(first_id);
    assert!(
        audit
            .iter()
            .all(|a| a["event_type"] != "gc.delete.completed"),
        "{audit:?}"
    );
    assert!(
        audit.iter().any(|a| a["reason"] == "path changed"),
        "{audit:?}"
    );
}
