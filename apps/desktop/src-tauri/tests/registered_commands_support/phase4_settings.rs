//! Phase 4 Lane C against a real resident daemon, through the registered
//! Tauri commands only (MockRuntime IPC, production `DesktopBridge`):
//! - AT-GUI-02 items 2 and 5, `learning.enabled` / `traffic.adaptive`: a
//!   Settings switch round trip on `policy_switch_get` / `policy_switch_set`
//!   commits only on the daemon's acknowledgement with exactly one
//!   `policy.changed` row, and the daemon's REVISION_EXHAUSTED refusal
//!   returns the committed switch the desktop rolls back to (SRS 15.7).
//! - MTR-011 item 2: `meter_trend` returns the frozen Hour, Day, Week and
//!   Month windows over seeded rollups, values where a row exists and null
//!   ("no data") elsewhere.
//! - MTR-013 item 3: `traffic_decision_history` returns a job's raw learning
//!   reason with its recorded learned evidence.
//!
//! Only rollups, a job row and its recorded decision are seeded through
//! fixture storage; every reply is the daemon's.
use super::sweep_daemon::{call, SweepDaemon};
use super::*;
use arc_ipc::governor::{
    GovernorMutationResult, GovernorRejectionReason, GovernorSwitchKey, GovernorSwitchReadResult,
    MAX_SAFE_INTEGER,
};
use rusqlite::Connection;

const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * 60 * MINUTE_MS;
const LEARNED_JOB: &str = "4c4c4c4c4c4c4c4c4c4c4c4c4c4c4c4c";

fn open(database: &std::path::Path) -> Connection {
    let connection = Connection::open(database).unwrap();
    connection.busy_timeout(Duration::from_secs(10)).unwrap();
    connection
}

fn changes(database: &std::path::Path, key: &str) -> i64 {
    open(database)
        .query_row(
            "SELECT count(*) FROM audit_events WHERE event_type='policy.changed' AND entity_id=?1",
            [key],
            |row| row.get(0),
        )
        .unwrap()
}

fn get(app: &App, key: &str) -> Value {
    let read: GovernorSwitchReadResult = call(app, "policy_switch_get", json!({ "key": key }));
    serde_json::to_value(read.switch).unwrap()
}

fn set(app: &App, key: &str, enabled: bool, revision: u64, nonce: u8) -> GovernorMutationResult {
    call(
        app,
        "policy_switch_set",
        json!({"request": {
            "key": key,
            "enabled": enabled,
            "expected_revision": revision,
            "mutation_id": format!("{revision}-{nonce:032x}"),
        }}),
    )
}

#[test]
fn phase4_settings_switch_round_trip_and_refusal_through_registered_commands() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());
    let database = daemon.fixture.database.clone();

    // Defaults: ON at revision 0, never written.
    for key in [
        "learning.enabled",
        "traffic.adaptive",
        "traffic.start_rate_control",
    ] {
        assert_eq!(
            get(&app, key),
            json!({"key": key, "enabled": true, "revision": 0}),
            "{key}"
        );
    }
    // A sweep key is not a policy switch on this route.
    assert!(app
        .invoke("policy_switch_get", json!({ "key": "sweeper.enabled" }))
        .is_err());

    // Learning OFF commits only with the daemon's acknowledgement.
    match set(&app, "learning.enabled", false, 0, 1) {
        GovernorMutationResult::Committed {
            switch,
            changed: true,
            replayed: false,
            ..
        } => {
            assert_eq!(switch.key, GovernorSwitchKey::LearningEnabled);
            assert_eq!((switch.enabled, switch.revision), (false, 1));
        }
        other => panic!("not committed: {other:?}"),
    }
    assert_eq!(get(&app, "learning.enabled")["enabled"], false);
    assert_eq!(changes(&database, "learning.enabled"), 1);
    // A stale revision is a conflict that changes nothing.
    match set(&app, "learning.enabled", true, 0, 2) {
        GovernorMutationResult::Conflict { switch, .. } => {
            assert_eq!((switch.enabled, switch.revision), (false, 1))
        }
        other => panic!("not a conflict: {other:?}"),
    }
    assert_eq!(changes(&database, "learning.enabled"), 1);
    match set(&app, "learning.enabled", true, 1, 3) {
        GovernorMutationResult::Committed { switch, .. } => {
            assert_eq!((switch.enabled, switch.revision), (true, 2))
        }
        other => panic!("not committed: {other:?}"),
    }
    assert_eq!(changes(&database, "learning.enabled"), 2);

    // The daemon's own refusal: the committed switch comes back unchanged.
    open(&database)
        .execute(
            "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at)
             VALUES('traffic.adaptive',1,?1,'policy.learning.switch.v1',1780000000000)",
            [MAX_SAFE_INTEGER as i64],
        )
        .unwrap();
    match set(&app, "traffic.adaptive", false, MAX_SAFE_INTEGER, 4) {
        GovernorMutationResult::Rejected { switch, reason, .. } => {
            assert_eq!(reason, GovernorRejectionReason::RevisionExhausted);
            assert_eq!((switch.enabled, switch.revision), (true, MAX_SAFE_INTEGER));
        }
        other => panic!("not rejected: {other:?}"),
    }
    assert_eq!(get(&app, "traffic.adaptive")["enabled"], true);
    assert_eq!(changes(&database, "traffic.adaptive"), 0);
}

#[test]
fn phase4_meter_trend_and_decision_history_through_registered_commands() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());
    let db = open(&daemon.fixture.database);
    let end = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;

    for (range, granularity, width, count) in [
        ("hour", "minute", MINUTE_MS, 60u64),
        ("day", "hour", 60 * MINUTE_MS, 24),
        ("week", "day", DAY_MS, 7),
        ("month", "day", DAY_MS, 30),
    ] {
        db.execute("DELETE FROM resource_rollups", []).unwrap();
        let stop = end.div_ceil(width) * width;
        let start = stop - count * width;
        db.execute(
            "INSERT INTO resource_rollups(granularity,bucket_start_ms,cpu_core_seconds,
             peak_rss_bytes,disk_write_bytes,job_count) VALUES(?1,?2,3.25,2048,NULL,4)",
            (granularity, (start + width) as i64),
        )
        .unwrap();
        let reply = app
            .invoke(
                "meter_trend",
                json!({"query": {"range": range, "end_ms": end}}),
            )
            .unwrap_or_else(|e| panic!("meter_trend {range}: {e}"));
        let trend = &reply["data"];
        assert_eq!(trend["granularity"], granularity, "{trend}");
        assert_eq!(trend["start_ms"], start);
        assert_eq!(trend["end_ms"], stop);
        let buckets = trend["buckets"].as_array().unwrap();
        assert_eq!(buckets.len() as u64, count, "{range}");
        assert_eq!(
            buckets[1],
            json!({"start_ms": start + width, "cpu_core_seconds": 3.25,
                   "peak_rss_bytes": 2048, "disk_write_bytes": null, "job_count": 4})
        );
        let gaps = buckets
            .iter()
            .filter(|b| b["job_count"].is_null() && b["cpu_core_seconds"].is_null())
            .count() as u64;
        assert_eq!(gaps, count - 1, "{range}");
    }

    // A job with one recorded learned decision.
    db.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at)
         VALUES(?1,'BUILD','HOST_LOCAL','SCHEDULED','NEW',?2)",
        (LEARNED_JOB, end as i64),
    )
    .unwrap();
    let evidence = json!({
        "policy_version": "arc-l1-learning-v1",
        "signature": "BUILD|GRADLE|-|macos-aarch64",
        "sample_count": 6, "confidence_permille": 900,
        "estimate_memory_bytes": null, "p95_memory_bytes": 3221225472u64,
        "estimate_cpu_millis": null,
        "reservation_memory_before_bytes": null, "reservation_memory_after_bytes": null,
        "reservation_cpu_before_millis": null, "reservation_cpu_after_millis": null,
        "window_before": 2, "window_after": 1,
        "fallback_reason": null, "pressure": "warning"
    });
    db.execute(
        "INSERT INTO policy_decisions(id,job_id,policy_version,decision,reason_code,created_at,
         recorded_at_ms,learned_evidence_json)
         VALUES('phase4-learned',?1,'macos-memory-pressure-v1','wait','window_shrunk',?2,?2,?3)",
        (LEARNED_JOB, end as i64, evidence.to_string()),
    )
    .unwrap();
    let reply = app
        .invoke("traffic_decision_history", json!({ "job_id": LEARNED_JOB }))
        .unwrap_or_else(|e| panic!("traffic_decision_history: {e}"));
    let decisions = reply["data"]["decisions"].as_array().unwrap();
    assert_eq!(decisions.len(), 1, "{reply}");
    assert_eq!(decisions[0]["reason"], "window_shrunk");
    assert_eq!(decisions[0]["kind"], "wait");
    assert_eq!(decisions[0]["evidence"], evidence);
}
