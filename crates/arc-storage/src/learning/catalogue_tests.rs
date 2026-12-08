//! Switch-catalogue contract (SRS 15.5 L2126-L2131, L2151-L2153; SRS 15.7):
//! the shared rules of the eight catalogue keys, table-driven at the storage
//! seam the daemon's `policy.set_switch` / `policy.get_switch` route uses
//! (`crate::governor::{set_switch, read_switch}`), with `policy.changed`
//! written by `crate::policy::change_audit::switch`.
//!
//! `startup.*` are exercised through storage only: Lane B adds the
//! launchctl effect to the daemon route, not to this storage function.
use crate::gc_ledger::tests::TempDb;
use arc_ipc::governor::{
    GetGovernorSwitchRequest, GovernorConflictReason, GovernorMutationResult,
    GovernorSwitchKey as Key, SetGovernorSwitchRequest,
};
use rusqlite::Connection;

/// The SRS 15.5 table, row by row: wire key and default.
const TABLE: [(Key, &str, bool); 8] = [
    (Key::MeterEnabled, "meter.enabled", true),
    (Key::TrafficEnabled, "traffic.enabled", true),
    (Key::DetectBuild, "traffic.detect_build", true),
    (Key::DetectTest, "traffic.detect_test", true),
    (Key::DetectLint, "traffic.detect_lint", true),
    (Key::StartupDaemon, "startup.daemon", true),
    (Key::StartupDesktop, "startup.desktop", true),
    (Key::CleanupNotifications, "notifications.cleanup", true),
];

fn set(
    connection: &mut Connection,
    key: Key,
    enabled: bool,
    revision: u64,
    at: u64,
) -> GovernorMutationResult {
    let request = SetGovernorSwitchRequest {
        key,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "d".repeat(32)),
    };
    let tx = connection.transaction().unwrap();
    let result = crate::governor::set_switch(&tx, &request, at).unwrap();
    assert!(result.is_valid_for(&request), "{key:?}: {result:?}");
    tx.commit().unwrap();
    result
}

fn read(connection: &Connection, key: Key) -> (bool, u64, Option<u64>, bool) {
    let result = crate::governor::read_switch(
        connection,
        &GetGovernorSwitchRequest {
            key,
            mutation_id: None,
        },
    )
    .unwrap();
    assert_eq!(result.switch.key, key);
    (
        result.switch.enabled,
        result.switch.revision,
        result.switch.updated_at_ms,
        result.mutation_result.is_some(),
    )
}

fn changes(connection: &Connection, key: &str) -> Vec<serde_json::Value> {
    connection
        .prepare(
            "SELECT payload_redacted_json FROM audit_events
             WHERE event_type='policy.changed' AND entity_id=?1 ORDER BY rowid",
        )
        .unwrap()
        .query_map([key], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|row| serde_json::from_str(&row.unwrap()).unwrap())
        .collect()
}

fn count(connection: &Connection, sql: &str) -> i64 {
    connection.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn catalogue_keys_default_on_at_revision_0_cas_and_one_policy_changed_row_per_change() {
    assert_eq!(Key::CATALOGUE.map(|key| key), TABLE.map(|(key, _, _)| key));
    let mut db = TempDb::new("switch-catalogue");
    let connection = db.connection();
    for (key, wire, default) in TABLE {
        assert_eq!(key.as_str(), wire);
        assert_eq!(serde_json::json!(key), serde_json::json!(wire));
        assert!(
            key.is_phase4() && !key.is_sweep() && !key.is_learning(),
            "{wire}"
        );
        // Default per SRS 15.5 at revision 0, no timestamp, no receipt.
        assert_eq!(read(connection, key), (default, 0, None, false), "{wire}");
        assert!(changes(connection, wire).is_empty(), "{wire}");

        // Compare-and-set: a stale revision is refused without effect.
        let stale = set(connection, key, !default, 7, 100);
        assert!(
            matches!(
                stale,
                GovernorMutationResult::Conflict {
                    reason: GovernorConflictReason::RevisionConflict,
                    ref switch,
                    ..
                } if switch.revision == 0 && switch.enabled == default
            ),
            "{wire}: {stale:?}"
        );
        assert!(changes(connection, wire).is_empty(), "{wire}");

        // A change on the current revision commits revision 1 and exactly
        // one policy.changed row with before and after.
        assert!(
            matches!(
                set(connection, key, !default, 0, 100),
                GovernorMutationResult::Committed { changed: true, replayed: false, ref switch, .. }
                    if switch.revision == 1 && switch.enabled != default
            ),
            "{wire}"
        );
        assert_eq!(
            read(connection, key),
            (!default, 1, Some(100), false),
            "{wire}"
        );
        let rows = changes(connection, wire);
        assert_eq!(rows.len(), 1, "{wire}: {rows:?}");
        assert_eq!(rows[0]["key"], wire);
        assert_eq!(rows[0]["before"]["enabled"], default);
        assert_eq!(rows[0]["before"]["revision"], 0);
        assert_eq!(rows[0]["after"]["enabled"], !default);
        assert_eq!(rows[0]["after"]["revision"], 1);

        // A no-op set and the now-stale revision 0 write no row.
        assert!(matches!(
            set(connection, key, !default, 1, 110),
            GovernorMutationResult::Committed { changed: false, .. }
        ));
        assert!(matches!(
            set(connection, key, default, 0, 110),
            GovernorMutationResult::Conflict { .. }
        ));
        assert_eq!(changes(connection, wire).len(), 1, "{wire}");

        // Back to the default: one more row, revision 2.
        assert!(matches!(
            set(connection, key, default, 1, 120),
            GovernorMutationResult::Committed { changed: true, ref switch, .. } if switch.revision == 2
        ));
        assert_eq!(changes(connection, wire).len(), 2, "{wire}");
    }
    // Each key has its own row; no receipt, no sweep or Governor row moved.
    assert_eq!(
        count(
            connection,
            "SELECT count(*) FROM policy_states WHERE key IN ('meter.enabled','traffic.enabled',
             'traffic.detect_build','traffic.detect_test','traffic.detect_lint','startup.daemon',
             'startup.desktop','notifications.cleanup') AND policy_revision=2"
        ),
        8
    );
    assert_eq!(
        count(
            connection,
            "SELECT count(*) FROM governor_mutation_receipts"
        ),
        0
    );
    assert_eq!(
        count(
            connection,
            "SELECT count(*) FROM policy_states WHERE key='governor.enabled' OR key LIKE 'sweeper.%'"
        ),
        0
    );
}
