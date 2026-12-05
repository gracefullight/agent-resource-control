//! `notifications.critical_pressure` recorder: one alert and one audit row
//! per transition to Critical while ON, none while OFF, deduplicated.
use super::*;
use crate::gc_ledger::tests::TempDb;
use arc_ipc::governor::{GovernorMutationResult, SetGovernorSwitchRequest};

fn set_switch(connection: &mut Connection, enabled: bool, revision: u64) {
    let request = SetGovernorSwitchRequest {
        key: GovernorSwitchKey::CriticalPressureAlerts,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "e".repeat(32)),
    };
    let tx = connection.transaction().unwrap();
    let result = crate::governor::set_switch(&tx, &request, 70).unwrap();
    tx.commit().unwrap();
    assert!(matches!(result, GovernorMutationResult::Committed { .. }));
}

fn audit_rows(connection: &Connection) -> Vec<(String, String)> {
    connection
        .prepare(
            "SELECT entity_id,payload_redacted_json FROM audit_events
             WHERE event_type='resource.pressure.alert' ORDER BY rowid",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn on_records_one_alert_with_its_audit_row_and_dedups_until_it_clears() {
    let mut db = TempDb::new("pressure-alerts-record");
    let connection = db.connection();
    let first = record_critical(connection, AlertResource::Memory, 1_000, 1_001).unwrap();
    let Recorded::Alerted(id) = first else {
        panic!("{first:?}")
    };
    // The same observation retried, and a later sample of the same period.
    assert_eq!(
        record_critical(connection, AlertResource::Memory, 1_000, 1_002).unwrap(),
        Recorded::Duplicate
    );
    assert_eq!(
        record_critical(connection, AlertResource::Memory, 1_500, 1_501).unwrap(),
        Recorded::Duplicate
    );
    let rows = audit_rows(connection);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "memory");
    let payload: serde_json::Value = serde_json::from_str(&rows[0].1).unwrap();
    assert_eq!(payload["reason"], "pressure_alert");
    assert_eq!(payload["alert_id"], id);
    let reply = read(connection).unwrap();
    assert_eq!(reply.alerts.len(), 1);
    assert_eq!(reply.alerts[0].transition_at_ms, 1_000);
    assert_eq!(reply.alerts[0].cleared_at_ms, None);

    assert_eq!(clear(connection, AlertResource::Memory, 2_000).unwrap(), 1);
    assert_eq!(clear(connection, AlertResource::Memory, 2_500).unwrap(), 0);
    assert_eq!(
        read(connection).unwrap().alerts[0].cleared_at_ms,
        Some(2_000)
    );
    // A new Critical period is a new alert, newest first.
    assert!(matches!(
        record_critical(connection, AlertResource::Memory, 3_000, 3_001).unwrap(),
        Recorded::Alerted(_)
    ));
    let reply = read(connection).unwrap();
    assert_eq!(
        reply
            .alerts
            .iter()
            .map(|a| (a.transition_at_ms, a.cleared_at_ms))
            .collect::<Vec<_>>(),
        [(3_000, None), (1_000, Some(2_000))]
    );
    assert_eq!(audit_rows(connection).len(), 2);
}

#[test]
fn off_records_nothing_and_disk_is_independent_of_memory() {
    let mut db = TempDb::new("pressure-alerts-off");
    set_switch(db.connection(), false, 0);
    let connection = db.connection();
    assert_eq!(
        record_critical(connection, AlertResource::Memory, 1_000, 1_001).unwrap(),
        Recorded::Disabled
    );
    let read_off = read(connection).unwrap();
    assert!(!read_off.enabled && read_off.alerts.is_empty());
    assert!(audit_rows(connection).is_empty());
    set_switch(db.connection(), true, 1);
    let connection = db.connection();
    assert!(matches!(
        record_critical(connection, AlertResource::Memory, 2_000, 2_001).unwrap(),
        Recorded::Alerted(_)
    ));
    assert!(matches!(
        record_critical(connection, AlertResource::Disk, 2_000, 2_001).unwrap(),
        Recorded::Alerted(_)
    ));
    assert_eq!(read(connection).unwrap().alerts.len(), 2);
    assert!(record_critical(connection, AlertResource::Disk, u64::MAX, 1).is_err());
}
