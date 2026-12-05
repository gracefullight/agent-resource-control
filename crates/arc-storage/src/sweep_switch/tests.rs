use super::*;
use crate::gc_ledger::tests::TempDb;
use arc_ipc::governor::GovernorSwitchKey as Key;

fn request(key: Key, enabled: bool, revision: u64) -> SetGovernorSwitchRequest {
    SetGovernorSwitchRequest {
        key,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "b".repeat(32)),
    }
}

fn set(
    connection: &mut Connection,
    key: Key,
    enabled: bool,
    revision: u64,
) -> GovernorMutationResult {
    let tx = connection.transaction().unwrap();
    let result = crate::governor::set_switch(&tx, &request(key, enabled, revision), 40).unwrap();
    tx.commit().unwrap();
    result
}

fn changes(connection: &Connection) -> Vec<(String, serde_json::Value)> {
    connection
        .prepare("SELECT entity_id,payload_redacted_json FROM audit_events WHERE event_type='policy.changed' ORDER BY rowid")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, serde_json::from_str(&r.get::<_, String>(1)?).unwrap())))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn every_sweep_key_reads_its_srs_default_and_round_trips_on_the_switch_route() {
    let mut db = TempDb::new("sweep-switch");
    let connection = db.connection();
    let defaults: Vec<(&str, bool)> = Key::SWEEP
        .iter()
        .map(|k| (k.as_str(), state(connection, *k).unwrap().enabled))
        .collect();
    assert_eq!(
        defaults,
        [
            ("sweeper.enabled", true),
            ("sweeper.scan_only", false),
            ("sweeper.project_roots", false),
            ("sweeper.build_artifacts", true),
            ("sweeper.dependency_dirs", false),
            ("sweeper.docker", true),
            ("sweeper.docker_named_volumes", false),
            ("telemetry.enabled", true),
            ("sweeper.worktrees", true),
            ("sweeper.browsers", true),
            ("sweeper.processes", true),
            ("sweeper.conversations", true),
            ("sweeper.cache", true),
            ("sweeper.shared_cache", false),
            ("sweeper.disk_pressure", true),
        ]
    );
    for key in Key::SWEEP
        .into_iter()
        .filter(|k| *k != Key::SweeperProjectRoots)
    {
        let read = crate::governor::read_switch(
            connection,
            &GetGovernorSwitchRequest {
                key,
                mutation_id: None,
            },
        )
        .unwrap();
        assert_eq!(read.switch, GovernorSwitchState::default_for(key));
        let flipped = !key.default_enabled();
        let result = set(connection, key, flipped, 0);
        assert!(
            matches!(&result, GovernorMutationResult::Committed { changed: true, switch, .. }
            if switch.enabled == flipped && switch.revision == 1 && switch.key == key),
            "{result:?}"
        );
        assert!(result.is_valid_for(&request(key, flipped, 0)));
        // A stale revision conflicts and changes nothing.
        assert!(matches!(
            set(connection, key, !flipped, 0),
            GovernorMutationResult::Conflict { .. }
        ));
        // Setting the current value commits without a change.
        assert!(matches!(
            set(connection, key, flipped, 1),
            GovernorMutationResult::Committed { changed: false, .. }
        ));
        assert_eq!(state(connection, key).unwrap().enabled, flipped);
    }
    let audited = changes(connection);
    assert_eq!(audited.len(), 14, "{audited:?}");
    assert_eq!(audited[0].0, "sweeper.enabled");
    assert_eq!(audited[0].1["before"]["enabled"], true);
    assert_eq!(audited[0].1["after"]["enabled"], false);
    // The Governor switch keeps its own route and receipts.
    assert!(crate::governor::get_switch(connection).unwrap().enabled);
}

#[test]
fn project_roots_is_derived_and_refused_on_the_switch_route() {
    let mut db = TempDb::new("sweep-roots-switch");
    let connection = db.connection();
    let tx = connection.transaction().unwrap();
    assert_eq!(
        crate::governor::set_switch(&tx, &request(Key::SweeperProjectRoots, true, 0), 1)
            .unwrap_err(),
        JobError::InvalidRequest
    );
    assert!(
        set_derived(&tx, Key::SweeperProjectRoots, true, 5)
            .unwrap()
            .enabled
    );
    assert_eq!(
        set_derived(&tx, Key::SweeperProjectRoots, true, 6)
            .unwrap()
            .revision,
        1
    );
    assert!(
        !set_derived(&tx, Key::SweeperProjectRoots, false, 7)
            .unwrap()
            .enabled
    );
    tx.commit().unwrap();
    assert!(
        set_derived(connection, Key::SweeperProjectRoots, true, 8).is_err(),
        "needs a transaction"
    );
    let audited = changes(connection);
    assert_eq!(audited.len(), 2);
    assert!(audited
        .iter()
        .all(|(entity, _)| entity == "sweeper.project_roots"));
}

#[test]
fn the_gate_needs_governor_and_sweeper_on_and_scan_only_off() {
    let mut db = TempDb::new("sweep-gate");
    let connection = db.connection();
    assert_eq!(gate(connection).unwrap(), Gate::Allowed);
    set(connection, Key::SweeperScanOnly, true, 0);
    assert_eq!(gate(connection).unwrap(), Gate::ScanOnly);
    assert!(gate(connection).unwrap().allows_scan());
    set(connection, Key::SweeperEnabled, false, 0);
    assert_eq!(gate(connection).unwrap(), Gate::SweeperOff);
    assert!(!gate(connection).unwrap().allows_scan());
    set(connection, Key::GovernorEnabled, false, 0);
    assert_eq!(gate(connection).unwrap(), Gate::GovernorOff);
    set(connection, Key::GovernorEnabled, true, 1);
    set(connection, Key::SweeperEnabled, true, 1);
    set(connection, Key::SweeperScanOnly, false, 1);
    assert!(gate(connection).unwrap().allows_deletion());
}

#[test]
fn telemetry_off_discards_the_unsent_queue_in_the_switch_transaction() {
    let mut db = TempDb::new("sweep-telemetry-off");
    let connection = db.connection();
    for n in 0..3 {
        crate::telemetry_queue::enqueue(connection, "app_started", "{}", n).unwrap();
    }
    assert_eq!(crate::telemetry_queue::len(connection).unwrap(), 3);
    set(connection, Key::TelemetryEnabled, false, 0);
    assert_eq!(crate::telemetry_queue::len(connection).unwrap(), 0);
    assert!(!state(connection, Key::TelemetryEnabled).unwrap().enabled);
}

/// Exactly one `policy.changed` row per committed `telemetry.enabled`
/// change; a no-op set and a lost compare-and-set write none.
#[test]
fn each_committed_telemetry_change_writes_exactly_one_policy_changed_row() {
    let mut db = TempDb::new("sweep-telemetry-audit");
    let connection = db.connection();
    let rows = |connection: &Connection| {
        changes(connection)
            .into_iter()
            .map(|(entity, payload)| (entity, payload["after"]["enabled"].clone()))
            .collect::<Vec<_>>()
    };
    let key = "telemetry.enabled".to_owned();
    let committed = |result: &GovernorMutationResult| match result {
        GovernorMutationResult::Committed { changed, .. } => Some(*changed),
        _ => None,
    };
    assert_eq!(
        committed(&set(connection, Key::TelemetryEnabled, false, 0)),
        Some(true)
    );
    assert_eq!(rows(connection), [(key.clone(), false.into())]);
    // Already OFF at revision 1: committed, unchanged, no row.
    assert_eq!(
        committed(&set(connection, Key::TelemetryEnabled, false, 1)),
        Some(false)
    );
    assert_eq!(rows(connection).len(), 1, "a no-op set writes no row");
    // A stale revision conflicts and writes no row.
    assert_eq!(
        committed(&set(connection, Key::TelemetryEnabled, true, 0)),
        None
    );
    assert_eq!(rows(connection).len(), 1, "a lost CAS writes no row");
    assert_eq!(
        committed(&set(connection, Key::TelemetryEnabled, true, 1)),
        Some(true)
    );
    assert_eq!(
        committed(&set(connection, Key::TelemetryEnabled, false, 2)),
        Some(true)
    );
    assert_eq!(
        rows(connection),
        [
            (key.clone(), false.into()),
            (key.clone(), true.into()),
            (key, false.into())
        ]
    );
}
