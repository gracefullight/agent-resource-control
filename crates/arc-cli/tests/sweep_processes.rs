//! Lane C, the Process Reaper (`sweeper.processes`, sweep kind `process`;
//! SRS 12.6): built `arcctl launch`, a real resident daemon without
//! `ARC_REAPER`, and an offline fixture agent (`/bin/sh`) that starts a
//! CPU-burning child. The child outlives the closed launch session and is
//! recorded PROVEN by the launch route's birth recognizer; the sweep clock
//! seam moves past the ten-minute grace and the five-second SIGTERM grace.
//! Fixtures are in `sweep_processes/lab.rs`.
#![cfg(unix)]
#[path = "sweep_processes/cases.rs"]
mod cases;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "sweep_processes/lab.rs"]
mod lab;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use lab::{changes, gc_audit, settled_owner_lease, Lab, PAST_GRACE_MS, PAST_TERM_GRACE_MS};
use serde_json::{json, Value};
use std::os::unix::fs::MetadataExt;
use sweep_daemon::SweepDaemon;

const KEY: &str = "sweeper.processes";

/// Contract seam: the kind's switch is registered default ON on the
/// existing `policy.set_switch` route, each change appends exactly one
/// `policy.changed` row, a no-op set appends none, and `--kind process`
/// is accepted by `sweep scan` with one `{kind, result}` line.
#[test]
fn seam_process_switch_round_trips_with_one_policy_changed_row_per_change() {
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

    let scan = daemon.arcctl(&["sweep", "scan", "--kind", "process", "--json"]);
    assert!(scan.status.success(), "{scan:?}");
    let lines: Vec<Value> = SweepDaemon::stdout(&scan)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["kind"], "process", "{lines:?}");
}

/// AT-SWP-01 items 1 and 3; SWP-002 item 1, SWP-005 items 1 and 3,
/// SWP-006 item 2, SAFE-014 item 2: the CPU-burning child of an ended
/// `arcctl launch` session, recorded PROVEN (PID, start time, UID and
/// executable) and joined to that session's lease, is protected while the
/// grace runs, then gets SIGTERM first, ends gracefully, and the outcome is
/// recorded: VERIFIED with its measured resident bytes, the `gc.*` audit
/// rows and one TERM signal row; the run summary says `terminated`.
#[test]
fn at_swp_01_graceful_orphan_gets_sigterm_first_and_the_result_is_recorded() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let orphan = lab.orphan("graceful", "graceful");
    // The ownership graph: the birth is joined to the launch session.
    let joined = lab.sql(&format!(
        "SELECT b.source||'|'||b.ownership_level||'|'||r.owner_session_id||'|'||l.process_identity
         FROM resource_births b JOIN resource_objects r ON r.id=b.resource_id
         JOIN resource_leases l ON l.id=b.lease_id WHERE b.resource_id='{}'",
        orphan.resource
    ));
    let parts: Vec<&str> = joined.split('|').collect();
    assert_eq!(&parts[..2], ["launch", "PROVEN"], "{joined}");
    assert_eq!(
        parts[2], parts[3],
        "lease held by the owner session: {joined}"
    );
    assert_eq!(parts[2].len(), 64, "{joined}");

    // Inside the ten-minute grace the closed session still protects it. The
    // birth made by starting left the lease open until the exit record
    // released it, so a late pass judges the closed session, not the lease.
    settled_owner_lease(&lab, &orphan);
    let early = lab.run();
    assert_eq!(
        (early["protected"].clone(), early["deleted"].clone()),
        (json!(1), json!(0))
    );
    assert_eq!(
        lab.ledger(&orphan.resource),
        "DISCOVERED|owner session active"
    );
    assert!(orphan.burner.alive() && orphan.log().is_empty());

    lab.shift(PAST_GRACE_MS);
    let text = lab.arcctl(&["sweep", "run", "--now", "--kind", "process"]);
    assert!(text.status.success(), "{text:?}");
    let summary = lab::stdout(&text);
    assert!(
        summary.starts_with("process sweep: 1 candidates, 0 protected, 1 terminated, 0 failed, "),
        "{summary}"
    );
    lab::ended(&orphan.burner);
    assert_eq!(orphan.log(), "TERM\n", "graceful termination first");
    assert_eq!(lab.signals(&orphan.resource), ["TERM"]);
    assert_eq!(lab.ledger(&orphan.resource), "VERIFIED|");
    // NFR-025: the destructive event's ledger row carries its reason and
    // the identity of the signalled executable, as the file system has it.
    let event = lab.sql(&format!(
        "SELECT g.gc_reason||'|'||r.canonical_file_identity||'|'||r.canonical_path
         FROM gc_operations g JOIN resource_objects r ON r.id=g.resource_id
         WHERE g.resource_id='{}'",
        orphan.resource
    ));
    let [reason, identity, executable] = event.splitn(3, '|').collect::<Vec<_>>()[..] else {
        panic!("{event}");
    };
    let file = std::fs::metadata(executable).expect(executable);
    assert_eq!(reason, "orphan process", "{event}");
    assert_eq!(
        identity,
        format!("{}:{}", file.dev(), file.ino()),
        "{event}"
    );
    let reclaimed: u64 = lab
        .sql(&format!(
            "SELECT reclaimed_allocated_bytes FROM gc_operations WHERE resource_id='{}'",
            orphan.resource
        ))
        .parse()
        .unwrap();
    assert!(reclaimed > 0, "the measured resident bytes are recorded");
    let audit = gc_audit(&lab, &orphan.resource);
    let classes: Vec<&str> = audit
        .iter()
        .map(|row| row.split('|').next().unwrap())
        .collect();
    assert_eq!(classes.first(), Some(&"gc.candidate.found"), "{audit:?}");
    assert!(
        classes.ends_with(&["gc.delete.started", "gc.delete.completed"]),
        "{audit:?}"
    );
    let masked = format!(" · pid {}", orphan.burner.pid());
    assert!(
        audit
            .iter()
            .all(|row| row.contains(&masked) && row.ends_with("|32")),
        "{audit:?}"
    );
    assert_eq!(
        lab.sql(&format!(
            "SELECT state FROM resource_objects WHERE id='{}'",
            orphan.resource
        )),
        "RECLAIMED"
    );
    let history = lab::stdout(&lab.arcctl(&["sweep", "history", "--kind", "process"]));
    assert!(
        history.starts_with("VERIFIED · process · orphan_process · "),
        "{history}"
    );
    assert!(
        history.contains(&masked) && history.contains("Permanent removal"),
        "{history}"
    );
}

/// AT-SWP-01 item 2; SWP-005 item 2, SWP-006 item 2: a child that survives
/// SIGTERM is not force-killed before the SIGTERM grace; after it, all four
/// identity fields are verified again and only then SIGKILL is sent; no
/// member of its process group is left and VERIFIED is recorded.
#[test]
fn at_swp_01_escalation_survivor_is_reverified_then_force_killed() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let orphan = lab.orphan("escalation", "escalation");
    lab.shift(PAST_GRACE_MS);
    let first = lab.run();
    assert_eq!(first["deleted"], json!(0), "{first}");
    assert_eq!(orphan.log(), "TERM\n");
    assert!(orphan.burner.alive(), "it ignored SIGTERM");
    assert_eq!(lab.ledger(&orphan.resource), "DELETING|");
    // Within the SIGTERM grace nothing more is sent.
    let waiting = lab.run();
    assert_eq!(waiting["deleted"], json!(0), "{waiting}");
    assert_eq!(lab.signals(&orphan.resource), ["TERM"]);
    assert!(orphan.burner.alive());

    lab.shift(PAST_GRACE_MS + PAST_TERM_GRACE_MS);
    let forced = lab.run();
    assert_eq!(
        (forced["deleted"].clone(), forced["failed"].clone()),
        (json!(1), json!(0))
    );
    lab::ended(&orphan.burner);
    assert_eq!(lab.signals(&orphan.resource), ["TERM", "KILL"]);
    assert_eq!(orphan.log(), "TERM\n", "SIGKILL cannot be handled");
    assert_eq!(lab.ledger(&orphan.resource), "VERIFIED|");
    let scope = lab.sql(&format!(
        "SELECT DISTINCT json_extract(a.payload_redacted_json,'$.scope') FROM audit_events a
         JOIN gc_operations g ON g.id=a.entity_id WHERE g.resource_id='{}'
         AND a.event_type='sweep.process.signal'",
        orphan.resource
    ));
    assert_eq!(
        scope, "group",
        "the confirmed owned scope is its process group"
    );
}

/// AT-SWP-01 item 2; SWP-005 item 2, SWP-006 item 2, SWP-017 items 1-2:
/// two orphans survive SIGTERM. Before the SIGTERM grace ends one's
/// recorded UID changes and `sweeper.processes` goes OFF. Past the grace no
/// SIGKILL is sent: the changed one fails `identity changed` (re-verified
/// before the gate) and the other `sweeper.processes off`; both still run.
/// `at_swp_01_escalation_survivor_*` is the positive control.
#[test]
fn at_swp_01_escalation_is_withheld_when_identity_or_the_switch_changes_after_sigterm() {
    cases::escalation_withheld();
}

/// AT-SWP-02 item 1; SWP-003 item 1, SAFE-014 item 1, SAFE-002 item 1: an
/// agent running an older executable version (its file was rewritten after
/// it started) is attached to an open session, together with its
/// CPU-burning child. The version scan ranks it, but neither is signalled:
/// both are recorded `owner session active`.
#[test]
fn at_swp_02_older_version_process_on_an_open_session_is_not_terminated() {
    cases::older_version_on_open_session();
}

/// AT-SWP-14 item 1; SWP-006 item 1, SAFE-014 item 3, SWP-004 item 1: a
/// recorded PID whose start time, then whose executable identity, no longer
/// matches the live process (a recycled PID) is never signalled and is
/// recorded `identity changed`; with the record restored, the same child
/// is terminated, so the mismatch alone kept it.
#[test]
fn at_swp_14_recorded_identity_mismatch_is_never_signalled() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let orphan = lab.orphan("recycled", "graceful");
    let pid = orphan.burner.pid();
    let start = orphan.burner.identity.start_token.clone();
    let file = lab.sql(&format!(
        "SELECT canonical_file_identity FROM resource_objects WHERE id='{}'",
        orphan.resource
    ));
    lab.shift(PAST_GRACE_MS);
    let older: u64 = start.parse::<u64>().unwrap() - 1_000_000;
    lab.write(&format!(
        "UPDATE resource_births SET process_start_token='{older}' WHERE pid={pid}"
    ));
    let result = lab.run();
    assert_eq!(
        (result["protected"].clone(), result["deleted"].clone()),
        (json!(1), json!(0))
    );
    assert_eq!(lab.ledger(&orphan.resource), "DISCOVERED|identity changed");

    lab.write(&format!(
        "UPDATE resource_births SET process_start_token='{start}' WHERE pid={pid};
         UPDATE resource_objects SET canonical_file_identity='1:1' WHERE id='{}'",
        orphan.resource
    ));
    let result = lab.run();
    assert_eq!(
        (result["protected"].clone(), result["deleted"].clone()),
        (json!(1), json!(0))
    );
    assert_eq!(lab.ledger(&orphan.resource), "DISCOVERED|identity changed");
    assert!(orphan.burner.alive() && orphan.log().is_empty());
    assert!(lab.signals(&orphan.resource).is_empty());

    lab.write(&format!(
        "UPDATE resource_objects SET canonical_file_identity='{file}' WHERE id='{}'",
        orphan.resource
    ));
    assert_eq!(lab.run()["deleted"], json!(1));
    lab::ended(&orphan.burner);
    assert_eq!(orphan.log(), "TERM\n");
}

/// SWP-002 item 2, SWP-003 item 3, AT-SWP-01 ("다른 활성 참조"): another
/// ACTIVE lease on the orphan keeps it (`shared lease`); once that lease
/// ends, the next pass terminates it.
#[test]
fn second_lease_keeps_an_orphan_while_another_lease_is_active() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let orphan = lab.orphan("leased", "graceful");
    lab.shift(PAST_GRACE_MS);
    lab.write(&format!(
        "INSERT INTO resource_leases(id,resource_id,process_identity,acquired_at,last_heartbeat_at,state)
         VALUES('fixture-second-lease','{}','another-session',1,1,'ACTIVE')",
        orphan.resource
    ));
    let result = lab.run();
    assert_eq!(
        (result["protected"].clone(), result["deleted"].clone()),
        (json!(1), json!(0))
    );
    assert_eq!(lab.ledger(&orphan.resource), "DISCOVERED|shared lease");
    assert!(orphan.burner.alive() && orphan.log().is_empty());
    // The owner session's own lease was ended at its recorded close.
    assert_eq!(
        lab.sql(&format!(
            "SELECT group_concat(state,',') FROM (SELECT state FROM resource_leases
             WHERE resource_id='{}' ORDER BY id)",
            orphan.resource
        )),
        "ENDED,ACTIVE"
    );
    lab.write(
        "UPDATE resource_leases SET state='ENDED',expires_at=2 WHERE id='fixture-second-lease'",
    );
    assert_eq!(lab.run()["deleted"], json!(1));
    lab::ended(&orphan.burner);
}

/// SWP-004 item 1, SAFE-014 item 2: a process with the same executable and
/// script started outside ARC has no birth record and is never signalled,
/// while the owned orphan next to it is terminated; a recorded orphan whose
/// ownership is not PROVEN is kept as `ownership_unverified`.
#[test]
fn unowned_same_name_process_is_never_signalled() {
    cases::unowned_same_name();
}

/// Scan-only and the kind's switch: with `sweeper.scan_only` ON the orphan
/// is recorded with an estimated size and listed by `sweep scan` and
/// `sweep inventory`, and nothing is signalled; with `sweeper.processes`
/// OFF it is kept as `sweeper.processes off`; with both back to default
/// the next pass terminates it.
#[test]
fn scan_only_and_the_switch_off_record_candidates_and_signal_nothing() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let orphan = lab.orphan("scan-only", "graceful");
    lab.shift(PAST_GRACE_MS);
    let set = |key: &str, value: &str| {
        let output = lab.arcctl(&["switch", "set", key, value]);
        assert!(output.status.success(), "{output:?}");
    };
    set("sweeper.scan_only", "on");
    let result = lab.run();
    assert_eq!(
        (result["scan_only"].clone(), result["deleted"].clone()),
        (json!(true), json!(0))
    );
    let scan = lab.arcctl(&["sweep", "scan", "--kind", "process", "--json"]);
    let scan: Value = serde_json::from_slice(&scan.stdout).unwrap();
    assert_eq!(scan["result"]["candidates"], json!(1), "{scan}");
    assert!(
        scan["result"]["estimated_bytes"].as_u64().unwrap() > 0,
        "{scan}"
    );
    let inventory = lab
        .daemon
        .json(&["sweep", "inventory", "--kind", "process"]);
    let entry = &inventory["entries"][0];
    assert_eq!(entry["state"], "ELIGIBLE", "{inventory}");
    let masked = format!(" · pid {}", orphan.burner.pid());
    assert!(
        entry["masked_path"].as_str().unwrap().ends_with(&masked),
        "{inventory}"
    );
    assert!(orphan.burner.alive() && orphan.log().is_empty());

    set("sweeper.scan_only", "off");
    set(KEY, "off");
    let result = lab.run();
    assert_eq!(result["gate"], json!("sweeper.processes off"), "{result}");
    assert_eq!(
        lab.ledger(&orphan.resource),
        "DISCOVERED|sweeper.processes off"
    );
    assert!(orphan.burner.alive() && orphan.log().is_empty());
    assert!(lab.signals(&orphan.resource).is_empty());

    set(KEY, "on");
    assert_eq!(lab.run()["deleted"], json!(1));
    lab::ended(&orphan.burner);
}

/// The scheduled pass is inert with zero candidates: with no managed child,
/// and then with a registered CPU-burning agent whose session is open, many
/// cadence ticks write no ledger row, Reaper decision or signal record, and
/// make no wrapper round trip (the agent's signal log stays empty).
#[test]
fn inert_pass_zero_candidates_make_no_wrapper_round_trip() {
    cases::inert_pass();
}

/// Regression proof for the full-run stall of the test above ("agent
/// registered: 60 s watchdog expired" with its job RUNNING and no
/// resource row). Root cause: the agent was `/bin/sh`, which on macOS
/// re-execs bash under the same PID. Under host load the wrapper captured
/// the child as `/bin/sh` before that exec, and the daemon refused the
/// registration (`Rejected` in about 1 ms) because the executable it then
/// read was `/bin/bash`: correct identity checking, so no PROVEN row ever
/// appeared. The agent shell must keep the executable it was started
/// with; with `/bin/sh` on macOS this test fails.
#[test]
fn the_agent_shell_keeps_its_executable_so_its_registration_cannot_be_refused() {
    let dir = std::env::temp_dir().join(format!("arc-shell-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut child = std::process::Command::new(lab::AGENT_SHELL)
        .env_clear()
        .env("D", &dir)
        .args([
            "-c",
            r#"echo $$ > "$D/pid.tmp"; mv "$D/pid.tmp" "$D/pid"; read -r _ || :"#,
        ])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // The script runs only after any shim exec: the executable is final.
    let pid = lab::until("shell pid", || lab::read_pid(&dir.join("pid")));
    assert_eq!(pid, child.id());
    let identity = arc_core::process_identity::ProcessIdentity::capture(pid).unwrap();
    let executable = arc_platform::reaper_identity::capture(&identity)
        .map(|own| std::fs::canonicalize(own.executable).unwrap());
    drop(child.stdin.take());
    assert!(child_watchdog::wait_child(&mut child, "agent shell")
        .unwrap()
        .success());
    assert_eq!(
        executable.unwrap(),
        std::fs::canonicalize(lab::AGENT_SHELL).unwrap()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// A wait for a launch's registration ends at once, naming the launcher's
/// output, when the launcher has exited or reported that it failed open
/// (here: the daemon is stopped, so the wrapper runs its agent unmanaged),
/// instead of after the 60 s watchdog.
#[test]
fn a_launch_that_exits_or_fails_open_is_named_at_once_not_after_the_watchdog() {
    cases::unmanaged_launch_is_named();
}
