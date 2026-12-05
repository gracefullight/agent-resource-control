use super::*;
use crate::gc_ledger::tests::TempDb;

#[test]
fn the_queue_keeps_a_fixed_row_cap_dropping_the_oldest_first() {
    let mut db = TempDb::new("telemetry-cap");
    let connection = db.connection();
    let extra = 5;
    for n in 0..(MAX_QUEUED_EVENTS + extra) as u64 {
        enqueue(connection, "app_started", &format!("{{\"n\":{n}}}"), n).unwrap();
    }
    assert_eq!(len(connection).unwrap(), MAX_QUEUED_EVENTS as u64);
    let oldest = oldest(connection, 2).unwrap();
    assert_eq!(oldest[0].props_json, format!("{{\"n\":{extra}}}"));
    assert_eq!(oldest[0].created_at_ms, extra as u64);
    assert_eq!(oldest[1].created_at_ms, extra as u64 + 1);
    remove(connection, &[oldest[0].id]).unwrap();
    assert_eq!(len(connection).unwrap(), MAX_QUEUED_EVENTS as u64 - 1);
    assert_eq!(discard(connection).unwrap(), MAX_QUEUED_EVENTS as u64 - 1);
    assert_eq!(len(connection).unwrap(), 0);
}

#[test]
fn oversized_or_unnamed_events_are_refused() {
    let mut db = TempDb::new("telemetry-bounds");
    let connection = db.connection();
    assert!(enqueue(connection, "", "{}", 1).is_err());
    assert!(enqueue(connection, &"e".repeat(MAX_EVENT_NAME_BYTES + 1), "{}", 1).is_err());
    assert!(enqueue(
        connection,
        "app_started",
        &"x".repeat(MAX_PROPS_BYTES + 1),
        1
    )
    .is_err());
    assert_eq!(len(connection).unwrap(), 0);
}

fn set(connection: &mut Connection, key: GovernorSwitchKey, enabled: bool, now: u64) {
    let tx = connection.transaction().unwrap();
    let revision = crate::sweep_switch::state(&tx, key).unwrap().revision;
    let request = arc_ipc::governor::SetGovernorSwitchRequest {
        key,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "d".repeat(32)),
    };
    crate::governor::set_switch(&tx, &request, now).unwrap();
    tx.commit().unwrap();
}

#[test]
fn switch_changes_queue_typed_events_and_off_discards_and_creates_nothing() {
    let mut db = TempDb::new("telemetry-switch");
    let connection = db.connection();
    set(
        connection,
        GovernorSwitchKey::SweeperDependencyDirs,
        true,
        10,
    );
    set(
        connection,
        GovernorSwitchKey::SweeperDependencyDirs,
        false,
        11,
    );
    let rows = oldest(connection, 10).unwrap();
    let events: Vec<_> = rows.iter().map(|row| event_of(row).unwrap()).collect();
    assert_eq!(
        events,
        [true, false].map(|enabled| TelemetryEvent::SwitchChanged(SwitchChanged {
            key: GovernorSwitchKey::SweeperDependencyDirs,
            enabled,
        }))
    );
    let completed = TelemetryEvent::sweep_completed(arc_ipc::sweep::SweepKind::Project, 2, 5);
    assert!(record(connection, &completed, 12).unwrap());
    assert_eq!(len(connection).unwrap(), 3);
    set(connection, GovernorSwitchKey::TelemetryEnabled, false, 13);
    assert_eq!(len(connection).unwrap(), 0, "OFF discards the queue");
    set(
        connection,
        GovernorSwitchKey::SweeperDependencyDirs,
        true,
        14,
    );
    assert!(!record(connection, &completed, 15).unwrap());
    assert_eq!(len(connection).unwrap(), 0, "no event is created after OFF");
    set(connection, GovernorSwitchKey::TelemetryEnabled, true, 16);
    let rows = oldest(connection, 10).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        event_of(&rows[0]),
        Some(TelemetryEvent::SwitchChanged(SwitchChanged {
            key: GovernorSwitchKey::TelemetryEnabled,
            enabled: true,
        }))
    );
}

/// Real producer path (committed switch changes), well past the cap: the
/// oldest events are evicted first and the survivors are the newest ones,
/// contiguous and in order.
#[test]
fn switch_changes_past_the_cap_evict_the_oldest_in_order() {
    let mut db = TempDb::new("telemetry-cap-switch");
    let connection = db.connection();
    let key = GovernorSwitchKey::SweeperDependencyDirs;
    let total = MAX_QUEUED_EVENTS as u64 + 7;
    for n in 0..total {
        set(connection, key, n % 2 == 0, n);
    }
    assert_eq!(len(connection).unwrap(), MAX_QUEUED_EVENTS as u64);
    let rows = oldest(connection, MAX_QUEUED_EVENTS).unwrap();
    let stamps: Vec<u64> = rows.iter().map(|row| row.created_at_ms).collect();
    assert_eq!(
        stamps,
        (7..total).collect::<Vec<_>>(),
        "oldest evicted first"
    );
    assert!(rows.windows(2).all(|pair| pair[0].id < pair[1].id));
    for (row, n) in rows.iter().zip(7..) {
        assert_eq!(
            event_of(row),
            Some(TelemetryEvent::SwitchChanged(SwitchChanged {
                key,
                enabled: n % 2 == 0,
            }))
        );
    }
}

#[test]
fn a_row_outside_the_versioned_set_does_not_decode() {
    let mut db = TempDb::new("telemetry-decode");
    let connection = db.connection();
    enqueue(connection, "app_started", "{\"path\":\"/Users/alex\"}", 1).unwrap();
    enqueue(connection, "chat_text", "{}", 2).unwrap();
    for row in oldest(connection, 10).unwrap() {
        assert_eq!(event_of(&row), None, "{row:?}");
    }
}

#[test]
fn the_install_id_is_persisted_once_and_differs_per_database() {
    let mut first = TempDb::new("telemetry-install-a");
    let id = install_id(first.connection(), 1).unwrap();
    assert_eq!(install_id(first.connection(), 2).unwrap(), id);
    let count: i64 = first
        .connection()
        .query_row("SELECT count(*) FROM telemetry_install", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 1);
    let mut second = TempDb::new("telemetry-install-b");
    assert_ne!(install_id(second.connection(), 1).unwrap(), id);
}
