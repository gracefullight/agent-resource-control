//! `notifications.cleanup` (closing list items 2-4; SRS 15.4 L2120 "GC
//! 성공: 조용히 Counter 업데이트; 알림 ON인 경우 요약 표시", SRS 15.5
//! L2153) on the conversation kind, a phase of the shared-daemon test in
//! `master_kinds` (which also covers S4 for this switch).
use super::{ok, set, summaries, summary_count};
use crate::conversation_lab::{self, Lab};
use arc_ipc::sweep::cleanup_summary::{self, CleanupSummaries};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// The typed `sweep.cleanup_summary` read over the owner socket, decoded
/// and validated by `arc_ipc::sweep::cleanup_summary::decode_result`.
fn typed(lab: &Lab) -> CleanupSummaries {
    let mut request = arc_ipc::Request::new(
        "cleanup-summary",
        cleanup_summary::OPERATION_CLEANUP_SUMMARY,
    );
    request.payload = json!({});
    let mut session = arc_ipc::client::Session::connect_until(
        &lab.daemon.fixture.socket,
        Instant::now() + Duration::from_secs(60),
        &|| false,
        None,
    )
    .unwrap();
    let reply = session.exchange(&request, &|| false).unwrap();
    cleanup_summary::decode_result(&reply).unwrap()
}

/// One expired PROVEN Claude Code record of a new session.
fn expired_record(lab: &Lab, session: &str) -> std::path::PathBuf {
    let transcript = conversation_lab::claude_transcript(session);
    let record = lab.transcript(session, transcript.as_bytes());
    lab.turn(session, &record);
    lab.expire();
    record
}

pub(super) fn reclaimed_metric(lab: &Lab) -> u64 {
    let metrics = lab.daemon.json(&["sweep", "metrics"]);
    metrics["gc.reclaimed.allocated_bytes"]
        .as_u64()
        .unwrap_or(0)
}

/// Items 2-4 on the shared daemon, after the master test's ON passes left
/// `count` summaries, among them the conversation pass's (`conversation`,
/// whose measured bytes must be `bytes`, the `gc.reclaimed.allocated_bytes`
/// growth of that pass). The typed read and `arcctl` JSON serve the same summaries and the
/// text names the count per kind and the measured bytes; a pass with
/// nothing to delete adds none. A scan-only pass over an expired record
/// records none. OFF, that record's delete still updates
/// `gc.conversation.removed` and `gc.reclaimed.allocated_bytes` but records
/// no summary (the earlier ones stay readable, `enabled` false).
pub(super) fn follow_their_switch(lab: &Lab, count: usize, conversation: &Value, bytes: u64) {
    let daemon = &lab.daemon;
    assert!(bytes > 0, "{conversation}");
    assert_eq!(
        conversation["reclaimed_bytes"], bytes,
        "measured bytes are the metric's"
    );
    let read = typed(lab);
    assert!(read.enabled);
    assert_eq!(serde_json::to_value(&read).unwrap(), summaries(daemon));
    let text = ok(daemon, &["sweep", "cleanup-summary"]);
    assert!(text.starts_with("notifications.cleanup on\n"), "{text}");
    assert!(
        text.contains(&format!(
            "1 conversation · {bytes} bytes reclaimed (measured)"
        )),
        "{text}"
    );
    // Deduplicated: a pass that deletes nothing records nothing.
    assert_eq!(lab.run()["deleted"], 0);
    assert_eq!(summary_count(daemon), count);

    // Scan only (switch ON): an expired record is a candidate, kept, and no
    // summary is recorded.
    let second = expired_record(lab, "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e");
    set(daemon, "sweeper.scan_only", true);
    let scan_only = lab.run();
    assert_eq!(
        (scan_only["deleted"].clone(), scan_only["scan_only"].clone()),
        (json!(0), json!(true)),
        "{scan_only}"
    );
    assert!(second.is_file());
    assert_eq!(summary_count(daemon), count);
    set(daemon, "sweeper.scan_only", false);

    // OFF: the same record's delete updates the counters quietly and records
    // no summary; the earlier summaries stay readable, `enabled` false.
    let (removed, reclaimed) = (lab.removed(), reclaimed_metric(lab));
    let kept = summaries(daemon)["summaries"].clone();
    set(daemon, "notifications.cleanup", false);
    let off = lab.run();
    assert_eq!(off["deleted"], 1, "{off}");
    assert!(!second.exists());
    assert_eq!(
        lab.removed(),
        removed + 1,
        "gc.conversation.removed counts it"
    );
    assert!(
        reclaimed_metric(lab) > reclaimed,
        "gc.reclaimed.allocated_bytes grew"
    );
    let quiet = summaries(daemon);
    assert_eq!(quiet["enabled"], false, "{quiet}");
    assert_eq!(
        quiet["summaries"], kept,
        "no summary while OFF, earlier ones kept"
    );
    assert!(!typed(lab).enabled);
}
