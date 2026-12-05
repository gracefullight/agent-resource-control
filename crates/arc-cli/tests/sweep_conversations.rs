//! Lane A, Conversation GC (`sweeper.conversations`, sweep kind
//! `conversation`; SRS 12.8): built `arcctl`, the installed Claude Code hook
//! and `hook-exec` against a real resident daemon in a temporary HOME, with
//! fixture transcripts (`sweep_conversations/lab.rs`). Ages come from the
//! fixture files and `ARC_SWEEP_CLOCK_SHIFT_FILE`, never from waiting.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "sweep_conversations/guards.rs"]
mod guards;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "sweep_conversations/inventory.rs"]
mod inventory;
#[path = "sweep_conversations/lab.rs"]
mod lab;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_conversations/privacy.rs"]
mod privacy;
#[path = "sweep_telemetry/receiver.rs"]
mod receiver;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
#[path = "sweep_telemetry/support.rs"]
mod telemetry_support;

use lab::{allocated, claude_transcript, contains, leaks, Lab};
use sweep_daemon::SweepDaemon;

/// Contract seam: `sweeper.conversations` is registered default ON on the
/// existing switch route with one `policy.changed` row per change, and
/// `sweep scan --kind conversation` is accepted with one `{kind, result}`
/// line.
#[test]
fn seam_conversation_switch_round_trips_with_one_policy_changed_row_per_change() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    sweep_daemon::assert_switch_round_trip(&daemon, "sweeper.conversations", true);
    sweep_daemon::assert_scan_names_kind(&daemon, "conversation");
}

/// AT-SWP-08, SWP-014 items 1-3, MET-023, SAFE-015, DEC-018: a PROVEN record
/// (vendor, session and record path observed by the installed hook) of an
/// ended session is kept while younger than the internal TTL, listed by
/// `sweep scan` and `sweep inventory`, then deleted once past it: the
/// measured allocated amount is recorded with `gc.delete.started` and
/// `gc.delete.completed` rows, `gc.conversation.removed` counts it once,
/// `conversation_records` held only metadata, nothing else under HOME
/// changed (no archive, export or summary), and no output offers Undo or
/// restore. AT-TRF-09 and VND-009 keep holding with the record observed:
/// the raw session id (Claude Code's transcript file name) is absent from
/// the rewritten hook command, the database files (database, WAL, journal),
/// the daemon's logs and every `sweep inventory` and `history` output.
#[test]
fn at_swp_08_met_023_expired_proven_record_is_deleted_measured_and_audited_without_archive() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let session = "5e1f0c2a-0b7d-4c55-9a43-3d1c2f6b8e01";
    let record = lab.transcript(session, claude_transcript(session).as_bytes());
    let sibling = lab.transcript("unrelated-session", b"not observed by any hook\n");
    lab.turn(session, &record);

    // Younger than the TTL: listed and kept.
    let scan = lab.ok(&["sweep", "scan", "--kind", "conversation", "--json"]);
    assert!(scan.contains("\"kind\":\"conversation\""), "{scan}");
    let first = lab.run();
    assert_eq!(first["deleted"], 0, "{first}");
    assert_eq!(lab.ledger(&record)["protection_reason"], "too recent");
    let listed = lab.entry(&lab.shown(&record)).expect("listed");
    assert_eq!(listed["kind"], "conversation", "{listed}");
    let shown = listed["masked_path"].as_str().unwrap();
    assert!(shown.contains("-work-project/"), "{listed}");
    let inventory = lab.inventory();
    assert!(inventory.contains(&lab.shown(&record)), "{inventory}");
    assert!(!inventory.contains(session), "{inventory}");
    assert!(record.is_file());
    assert_eq!(lab.removed(), 0);

    // Metadata only: digest, fingerprint, size, activity, format version.
    let kept = lab.query(
        "SELECT session_key,record_fingerprint,size_bytes,vendor_format_version
         FROM conversation_records",
    );
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0]["vendor_format_version"], "claude-code.jsonl.1");
    assert_eq!(kept[0]["session_key"].as_str().unwrap().len(), 64);
    assert_ne!(kept[0]["session_key"], session);

    // Past the TTL: deleted, measured and audited.
    lab.expire();
    let before = lab.home_files();
    let bytes = allocated(&record);
    assert!(bytes > 0);
    let result = lab.run();
    assert_eq!(result["deleted"], 1, "{result}");
    assert_eq!(result["reclaimed_bytes"], bytes, "{result}");
    assert!(!record.exists(), "the expired record was kept");
    assert!(sibling.is_file(), "an unobserved record was touched");
    let row = lab.ledger(&record);
    assert_eq!(row["state"], "VERIFIED", "{row}");
    assert_eq!(row["reclaimed"], bytes, "{row}");
    assert_eq!(row["level"], "PROVEN", "{row}");
    // SWP-013 item 1: the delete's ledger row (found by the record's
    // identity) carries its reason; every `gc.*` row below joins to it.
    let reason = "local chat record of an ended session past its retention";
    assert_eq!(row["gc_reason"], reason, "{row}");
    let audit = lab.audit(row["id"].as_str().unwrap());
    let types: Vec<&str> = audit
        .iter()
        .map(|a| a["event_type"].as_str().unwrap())
        .collect();
    assert!(types.contains(&"gc.candidate.found"), "{types:?}");
    assert!(types.contains(&"gc.delete.started"), "{types:?}");
    let completed = audit
        .iter()
        .find(|a| a["event_type"] == "gc.delete.completed")
        .unwrap_or_else(|| panic!("{audit:?}"));
    assert_eq!(completed["kind"], "conversation");
    assert_eq!(completed["reclaimed"], bytes);
    assert_eq!(lab.removed(), 1, "MET-023 counts the deleted record once");
    // MET-019, MTR-012 item 2: the conversation kind's measured reclaim.
    let metrics = lab.daemon.json(&["sweep", "metrics"]);
    assert_eq!(metrics["gc.reclaimed.allocated_bytes"], bytes, "{metrics}");
    assert_eq!(lab.run()["deleted"], 0);
    assert_eq!(lab.removed(), 1, "a later pass does not count it again");

    // No archive, export or summary: HOME lost exactly the record.
    let relative = record.strip_prefix(&lab.home).unwrap().to_path_buf();
    let expected: Vec<_> = before.into_iter().filter(|(p, _)| *p != relative).collect();
    assert_eq!(lab.home_files(), expected);
    let stored = lab.daemon_bytes();
    assert_eq!(leaks(&stored), None, "conversation text left the record");
    assert!(
        !contains(&stored, session),
        "the raw session id reached the database or logs"
    );

    // No Undo or restore offered anywhere the user reads the deletion.
    let history = lab.ok(&["sweep", "history", "--kind", "conversation"]);
    let json = lab.ok(&["sweep", "history", "--kind", "conversation", "--json"]);
    assert!(history.contains(&lab.shown(&record)), "{history}");
    for text in [
        lab.inventory(),
        lab.ok(&["sweep", "inventory", "--kind", "conversation", "--json"]),
        history.clone(),
        json.clone(),
    ] {
        assert!(!text.contains(session), "the raw session id: {text}");
    }
    for text in [
        history,
        json,
        lab.ok(&["sweep", "run", "--now", "--kind", "conversation"]),
    ] {
        let lower = text.to_lowercase();
        assert!(
            !lower.contains("undo") && !lower.contains("restore"),
            "{text}"
        );
    }
}
