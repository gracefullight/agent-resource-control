//! Lane A privacy: SAFE-009, NFR-013 and ADR-009 item 2 through the
//! AT-SWP-21 loopback receiver (`sweep_telemetry/receiver.rs`, 127.0.0.1
//! only, trusting the committed fixture CA) and its strict body check
//! (`sweep_telemetry/support.rs`).
use crate::{
    coordination,
    lab::{claude_transcript, contains, leaks, Lab, COOKIE_MARKER, MARKERS, TOKEN_MARKER},
    receiver::Receiver,
    sweep_daemon::SweepDaemon,
    telemetry_support,
};
use arc_ipc::sweep::{
    telemetry::{decode_batch, TelemetryEvent},
    SweepKind,
};
use std::{fs, path::PathBuf};

fn conversation_event(body: &[u8]) -> bool {
    decode_batch(body).is_ok_and(|batch| {
        batch.iter().any(|(_, event)| {
            matches!(event, TelemetryEvent::SweepCompleted(done) if done.kind == SweepKind::Conversation)
        })
    })
}

/// SAFE-009 items 1-2, NFR-013 item 1, ADR-009 item 2: with telemetry ON
/// and a fast cadence, a full fixture run (scans of every kind, the
/// conversation and browser sweeps, a PROVEN expired record deleted) posts
/// only to the loopback receiver, and every captured head and body passes
/// the strict AT-SWP-21 check and carries none of the conversation, cookie
/// and token markers planted in the transcript, a personal Chrome cookie
/// store and the local copies of remote account data. The daemon's
/// database and logs hold none of them either, and the account files are
/// neither changed nor removed: the only resource the conversation pass
/// touched is the hook-observed record.
#[test]
fn safe_009_nfr_013_adr_009_full_run_sends_and_keeps_no_conversation_cookie_or_token() {
    let _serial = coordination::serial();
    let receiver = Receiver::start(200);
    let lab = Lab::with(SweepDaemon::prepare().wire(&receiver).observed());
    lab.switch("telemetry.enabled", true);
    let write = |relative: &str, bytes: String| -> PathBuf {
        let path = lab.home.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    };
    // Local copies of remote account data and a personal browser cookie store.
    let account = [
        write(
            ".claude.json",
            format!("{{\"oauthAccount\":{{\"accessToken\":\"{TOKEN_MARKER}\"}}}}"),
        ),
        write(".claude/remote-settings.json", "{}".into()),
        write(
            ".codex/auth.json",
            format!("{{\"tokens\":{{\"access_token\":\"{TOKEN_MARKER}\"}}}}"),
        ),
        write(
            "Library/Application Support/Google/Chrome/Default/Cookies",
            format!("session={COOKIE_MARKER}"),
        ),
    ];
    let snapshot: Vec<Vec<u8>> = account.iter().map(|p| fs::read(p).unwrap()).collect();
    let session = "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d";
    let record = lab.transcript(session, claude_transcript(session).as_bytes());
    lab.turn(session, &record);
    lab.expire();

    for kind in [
        "conversation",
        "browser",
        "worktree",
        "process",
        "cache",
        "project",
    ] {
        lab.ok(&["sweep", "scan", "--kind", kind, "--json"]);
    }
    lab.run();
    lab.ok(&["sweep", "run", "--now", "--kind", "browser", "--json"]);
    assert!(!record.exists(), "the expired PROVEN record was kept");
    assert_eq!(lab.removed(), 1);
    receiver.wait_until("a conversation sweep_completed post", |requests, _, _| {
        requests.iter().any(|r| conversation_event(&r.body))
    });

    // The fast cadence keeps posting: read once every accepted connection
    // has either delivered its request or ended.
    receiver.wait_until(
        "every accepted connection settled",
        |requests, accepted, aborted| requests.len() + aborted == accepted,
    );
    let requests = receiver.requests();
    let mut extra: Vec<String> = MARKERS.iter().map(|m| (*m).to_owned()).collect();
    extra.extend([
        session.to_owned(),
        ".jsonl".into(),
        ".claude".into(),
        "Cookies".into(),
    ]);
    for request in &requests {
        assert_eq!(leaks(request.head.as_bytes()), None, "{}", request.head);
        assert_eq!(leaks(&request.body), None);
        telemetry_support::checked_with(request, &lab.daemon, &extra);
    }
    // Every connection was a whole request to the configured loopback receiver.
    assert_eq!(receiver.aborted(), 0, "a connection sent no whole request");
    assert!(!requests.is_empty());
    let stored = lab.daemon_bytes();
    assert_eq!(
        leaks(&stored),
        None,
        "planted content in the database or logs"
    );
    assert!(!contains(&stored, session), "the raw session id was stored");

    // Remote account data: neither read into storage, changed nor removed.
    for (path, bytes) in account.iter().zip(&snapshot) {
        assert_eq!(
            &fs::read(path).unwrap(),
            bytes,
            "{} changed",
            path.display()
        );
    }
    let touched = lab.query(
        "SELECT canonical_path AS p FROM resource_objects WHERE resource_type='conversation_record'",
    );
    assert_eq!(touched.len(), 1, "{touched:?}");
    assert_eq!(touched[0]["p"], lab.identity(&record).as_str());
}
