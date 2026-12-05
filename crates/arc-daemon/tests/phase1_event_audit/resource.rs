//! Existing policy transaction seam, owned by the resource lane at handoff.
use arc_ipc::governor::{GovernorSwitchKey, GovernorSwitchState};
use arc_storage::policy::change_audit;
use rusqlite::Connection;
use serde_json::Value;

#[path = "resource/pressure.rs"]
mod pressure;
#[path = "resource/reaper.rs"]
mod reaper;
#[path = "resource/reaper_harness.rs"]
mod reaper_harness;

#[test]
fn seam_resource_legacy_policy_audit_joins_the_caller_transaction() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE audit_events(id TEXT PRIMARY KEY, severity TEXT NOT NULL, \
         event_type TEXT NOT NULL, entity_id TEXT, payload_redacted_json TEXT, \
         created_at INTEGER NOT NULL)",
    )
    .unwrap();
    let before = GovernorSwitchState::default();
    let after = GovernorSwitchState {
        enabled: false,
        revision: 1,
        updated_at_ms: Some(5),
        key: GovernorSwitchKey::GovernorEnabled,
    };
    let tx = db.transaction().unwrap();
    change_audit::switch(&tx, &before, &after, 5).unwrap();
    tx.commit().unwrap();
    let (entity, payload): (String, String) = db
        .query_row(
            "SELECT entity_id,payload_redacted_json FROM audit_events WHERE event_type=?1",
            [change_audit::SWITCH_EVENT],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(entity, "governor.enabled");
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["before"]["enabled"], true);
    assert_eq!(payload["after"]["enabled"], false);
}

/// A real policy RPC commits the new and legacy audit rows with the switch;
/// a rejected audit insert rolls the whole mutation back. Earlier rows survive
/// another change and a daemon restart byte-for-byte.
#[test]
fn policy_changed_commits_with_switch_and_survives_restart() {
    use crate::{fixture, runtime::Fixture, support};
    use arc_ipc::governor::{
        decode_switch_read_result, GetGovernorSwitchRequest, SetGovernorSwitchRequest,
        OPERATION_GET_SWITCH, OPERATION_SET_SWITCH,
    };
    use serde_json::json;

    let _serial = support::serial();
    let f = Fixture::new();
    let daemon = fixture::daemon(&f, &[]);
    let key = GovernorSwitchKey::StartRateControl;
    let changed = fixture::set(&f, OPERATION_SET_SWITCH, key, false, 0, 1);
    assert!(!changed.enabled);
    assert_eq!(changed.revision, 1);
    let before = audit_rows(&f, "policy.changed");
    assert_eq!(before.len(), 1);
    let payload: Value = serde_json::from_str(&before[0].4).unwrap();
    assert_eq!(before[0].3, "traffic.start_rate_control");
    assert_eq!(payload["before"]["enabled"], true);
    assert_eq!(payload["after"]["enabled"], false);
    assert_eq!(payload["after"]["revision"], 1);
    let legacy = audit_rows(&f, change_audit::SWITCH_EVENT);
    assert_eq!(legacy.len(), 1);
    assert_eq!(legacy[0].4, before[0].4);

    let db = fixture::database(&f);
    db.execute_batch("CREATE TRIGGER reject_new_policy_audit BEFORE INSERT ON audit_events WHEN NEW.event_type='policy.changed' BEGIN SELECT RAISE(ABORT,'test audit failure'); END;").unwrap();
    let request = SetGovernorSwitchRequest {
        key,
        enabled: true,
        expected_revision: 1,
        mutation_id: format!("1-{:032x}", 2),
    };
    let mut wire = arc_ipc::Request::new("rejected-policy-audit", OPERATION_SET_SWITCH);
    wire.payload = json!(request);
    let response = arc_ipc::exchange(&mut f.connect(), &wire).unwrap();
    assert_eq!(response.status, "error");
    let query = GetGovernorSwitchRequest {
        key,
        mutation_id: None,
    };
    let state = decode_switch_read_result(
        &fixture::rpc(&f, OPERATION_GET_SWITCH, json!(query)),
        &query,
    )
    .unwrap()
    .switch;
    assert_eq!(state, changed);
    assert_eq!(audit_rows(&f, "policy.changed"), before);
    assert_eq!(audit_rows(&f, change_audit::SWITCH_EVENT), legacy);
    db.execute_batch("DROP TRIGGER reject_new_policy_audit")
        .unwrap();
    drop(db);

    let restored = fixture::set(&f, OPERATION_SET_SWITCH, key, true, 1, 3);
    assert!(restored.enabled);
    assert_eq!(&audit_rows(&f, "policy.changed")[..1], &before);
    fixture::stop(&f, daemon);
    let daemon = fixture::daemon(&f, &[]);
    let after = audit_rows(&f, "policy.changed");
    assert_eq!(after.len(), 2);
    assert_eq!(&after[..1], &before);
    assert_eq!(&audit_rows(&f, change_audit::SWITCH_EVENT)[..1], &legacy);
    fixture::stop(&f, daemon);
}

type AuditRow = (String, String, String, String, String, i64);

fn audit_rows(f: &crate::runtime::Fixture, class: &str) -> Vec<AuditRow> {
    crate::fixture::database(f)
        .prepare("SELECT id,severity,event_type,entity_id,payload_redacted_json,created_at FROM audit_events WHERE event_type=?1 ORDER BY rowid")
        .unwrap()
        .query_map([class], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}
