//! Lane A guards: every switch that stops a destructive start, and every
//! protection that keeps an expired PROVEN record. Each test ends by
//! lifting the guard and showing the same record is then deleted, so the
//! guard (not some other condition) is what kept it.
use crate::{
    coordination,
    lab::{claude_transcript, Lab},
};
use std::fs;

/// AT-SWP-12, MET-023, the `sweeper.conversations` switch row: with the
/// switch OFF an expired PROVEN record is listed (protected
/// `sweeper.conversations off`) and kept, and `gc.conversation.removed`
/// does not count it. `sweeper.scan_only` ON and the Governor master switch
/// OFF each stop the delete too; with every switch back ON the same record
/// is deleted and counted once.
#[test]
fn at_swp_12_met_023_switch_off_scan_only_and_governor_off_list_and_keep_the_record() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let session = "0c9d4e7b-1a2f-4b3c-8d5e-6f7a8b9c0d12";
    let record = lab.transcript(session, claude_transcript(session).as_bytes());
    lab.turn(session, &record);
    lab.expire();
    let name = lab.shown(&record);

    lab.switch("sweeper.conversations", false);
    let off = lab.run();
    assert_eq!(
        (off["deleted"].clone(), off["scan_only"].clone()),
        (0.into(), true.into()),
        "{off}"
    );
    assert_eq!(off["gate"], "sweeper.conversations off", "{off}");
    let entry = lab.entry(&name).expect("a switch-OFF candidate is listed");
    assert_eq!(
        entry["protection_reason"], "sweeper.conversations off",
        "{entry}"
    );
    let history = lab.ok(&["sweep", "history", "--kind", "conversation"]);
    assert!(
        history.contains("protected: sweeper.conversations off"),
        "{history}"
    );
    assert!(record.is_file(), "switch OFF deleted the record");
    assert_eq!(lab.removed(), 0, "a switch-OFF candidate was counted");
    lab.switch("sweeper.conversations", true);

    lab.switch("sweeper.scan_only", true);
    let scan_only = lab.run();
    assert_eq!(scan_only["deleted"], 0, "{scan_only}");
    assert_eq!(scan_only["scan_only"], true, "{scan_only}");
    assert!(record.is_file(), "scan-only deleted the record");
    lab.switch("sweeper.scan_only", false);

    lab.ok(&["daemon", "pause"]);
    let governed = lab.run();
    assert_eq!(governed["deleted"], 0, "{governed}");
    assert_eq!(governed["gate"], "governor off", "{governed}");
    assert!(record.is_file(), "Governor OFF deleted the record");
    assert_eq!(lab.removed(), 0);
    lab.ok(&["daemon", "resume"]);

    let on = lab.run();
    assert_eq!(on["deleted"], 1, "{on}");
    assert!(!record.exists());
    assert_eq!(lab.removed(), 1, "counted once, when deleted");
}

/// DEC-018 item 2, R-010 items 1-2, SWP-014 item 1: an active session (its agent process
/// still running), a record another process holds open, a record in an
/// unknown format and a SQLite file at the record path are each kept and
/// listed with their plain protection, while a Claude Code 1.x record (the
/// adapter's other fixture version) is deleted at once; once the agent ends
/// and the holder closes, those two records are deleted too, while the
/// changed format and the database file stay inventory only. MET-030 items 1-2: each
/// protected skip adds one to `gc.skipped.protected`; a proceeding delete adds none.
#[test]
fn dec_018_r_010_active_session_open_file_and_unknown_format_keep_the_record() {
    let _serial = coordination::serial();
    let lab = Lab::start();
    let active = "11111111-2222-4333-8444-555555555555";
    let held = "22222222-3333-4444-8555-666666666666";
    let unknown = "33333333-4444-4555-8666-777777777777";
    let database = "44444444-5555-4666-8777-888888888888";
    let active_record = lab.transcript(active, claude_transcript(active).as_bytes());
    let held_record = lab.transcript(held, claude_transcript(held).as_bytes());
    let unknown_record = lab.transcript(
        unknown,
        b"{\"type\":\"user\",\"version\":\"9.0.0\"}\n{\"role\":\"assistant\"}\n",
    );
    let mut sqlite = b"SQLite format 3\0".to_vec();
    sqlite.extend_from_slice(&[0u8; 4080]);
    let database_record = lab.transcript(database, &sqlite);
    let legacy = "55555555-6666-4777-8888-999999999999";
    let legacy_record = lab.transcript(
        legacy,
        format!("{{\"type\":\"user\",\"version\":\"1.0.128\",\"sessionId\":\"{legacy}\"}}\n")
            .as_bytes(),
    );
    let mut agent = lab.live_turn(active, &active_record);
    lab.turn(held, &held_record);
    lab.turn(unknown, &unknown_record);
    lab.turn(database, &database_record);
    lab.turn(legacy, &legacy_record);
    let mut holder = lab.holder(&held_record);
    lab.expire();

    // MET-030 item 1: each protected skip of the pass, the 'owner session
    // active' one included, adds exactly one to `gc.skipped.protected`.
    let skipped = lab.skipped_protected();
    let result = lab.run();
    assert_eq!(result["deleted"], 1, "{result}");
    assert_eq!(result["protected"], 4, "{result}");
    assert_eq!(lab.skipped_protected(), skipped + 4);
    let protected = |path| {
        let id = lab.ledger(path)["id"].as_str().unwrap().to_owned();
        let audit = lab.audit(&id);
        let rows = audit
            .iter()
            .filter(|a| a["event_type"] == "gc.candidate.protected");
        rows.map(|a| a["reason"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(protected(&active_record), ["owner session active"]);
    assert!(!legacy_record.exists(), "a Claude Code 1.x record was kept");
    let reason = |path| lab.ledger(path)["protection_reason"].clone();
    assert_eq!(reason(&active_record), "owner session active");
    assert_eq!(reason(&held_record), "open file");
    assert_eq!(reason(&unknown_record), "unsupported format");
    assert_eq!(reason(&database_record), "not a standalone file");
    let history = lab.ok(&["sweep", "history", "--kind", "conversation"]);
    for phrase in [
        "protected: owner session active",
        "protected: open file",
        "protected: unsupported format",
        "protected: not a standalone file",
    ] {
        assert!(history.contains(phrase), "{phrase}: {history}");
    }
    let formats =
        lab.query("SELECT vendor_format_version AS v FROM conversation_records ORDER BY v");
    let formats: Vec<&str> = formats.iter().map(|r| r["v"].as_str().unwrap()).collect();
    assert_eq!(
        formats,
        [
            "claude-code.jsonl.1",
            "claude-code.jsonl.1",
            "claude-code.jsonl.1",
            "not-standalone",
            "unsupported"
        ]
    );
    for path in [
        &active_record,
        &held_record,
        &unknown_record,
        &database_record,
    ] {
        assert!(path.is_file(), "{} was deleted", path.display());
    }

    // The agent ends its session and the holder closes the file.
    for child in [&mut agent, &mut holder] {
        drop(child.child.stdin.take());
        child.wait_for_exit();
    }
    let released = lab.run();
    assert_eq!(released["deleted"], 2, "{released}");
    // MET-030 item 2: the two proceeding deletes add nothing.
    let kept = released["protected"].as_u64().unwrap();
    assert_eq!(lab.skipped_protected(), skipped + 4 + kept, "{released}");
    assert!(!active_record.exists() && !held_record.exists());
    assert!(unknown_record.is_file() && database_record.is_file());
    assert_eq!(fs::read(&database_record).unwrap(), sqlite);
    assert_eq!(lab.removed(), 3);
}

/// SWP-014 item 1 ("unused by any process"), held-open re-check: the delete
/// is held at its start barrier (`ARC_SWEEP_START_BARRIER`, after
/// REVALIDATED and DELETING, before the effect); a process that opens the
/// record there stops the unlink (`open file`, the record kept and counted
/// as no removal). Once the holder closes, the next pass deletes it.
#[test]
fn swp_014_a_holder_that_opens_the_record_after_revalidation_stops_the_unlink() {
    use std::{io::Read, process::Stdio};
    let _serial = coordination::serial();
    let prepared = crate::sweep_daemon::SweepDaemon::prepare();
    let barrier = prepared.fixture.root.join("barrier");
    fs::create_dir_all(&barrier).unwrap();
    let lab = Lab::with(prepared.with_env("ARC_SWEEP_START_BARRIER", &barrier));
    let session = "66666666-7777-4888-8999-aaaaaaaaaaaa";
    let record = lab.transcript(session, claude_transcript(session).as_bytes());
    lab.turn(session, &record);
    lab.expire();

    let mut run = lab.command(env!("CARGO_BIN_EXE_arcctl"));
    run.args(["sweep", "run", "--now", "--kind", "conversation", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut run = crate::child_watchdog::Owned::spawn(&mut run).unwrap();
    let reached = barrier.join("conversation-delete.reached");
    crate::lab::until("the delete reached its start barrier", || {
        reached.exists().then_some(())
    });
    assert_eq!(lab.ledger(&record)["state"], "DELETING");
    let mut holder = lab.holder(&record);
    fs::write(barrier.join("conversation-delete.release"), b"").unwrap();
    let status = run.wait("held conversation delete").unwrap();
    let mut stdout = String::new();
    run.child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    assert!(status.success(), "{stdout}");
    let result: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(result["result"]["deleted"], 0, "{result}");
    assert!(record.is_file(), "a held-open record was unlinked");
    let row = lab.ledger(&record);
    assert_eq!(
        (row["state"].clone(), row["protection_reason"].clone()),
        ("FAILED".into(), "open file".into()),
        "{row}"
    );
    assert_eq!(lab.removed(), 0);

    drop(holder.child.stdin.take());
    holder.wait_for_exit();
    assert_eq!(lab.run()["deleted"], 1);
    assert!(!record.exists());
    assert_eq!(lab.removed(), 1);
}
