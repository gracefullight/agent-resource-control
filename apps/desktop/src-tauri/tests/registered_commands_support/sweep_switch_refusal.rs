//! AT-GUI-03 item 1, backend half (phase-3-closeout Lane C): the registered
//! `sweep_switch_set` command against a real daemon returns the daemon's
//! production compare-and-set refusal REJECTED/REVISION_EXHAUSTED. The
//! switch revision is seeded to the largest safe integer through fixture
//! storage, so `policy.set_switch` itself refuses a different value; the
//! bridge passes the refusal through as a reply (not an error), carrying
//! the committed switch the desktop rolls back to. The stored value, the
//! revision and the switch's audit rows stay unchanged.
use super::sweep_daemon::{call, switch_get, SweepDaemon};
use super::*;
use arc_ipc::governor::{
    GovernorMutationResult, GovernorRejectionReason, GovernorSwitchKey, GovernorSwitchState,
    MAX_SAFE_INTEGER,
};
use rusqlite::{Connection, OptionalExtension};

const KEY: &str = "sweeper.docker";
const SEEDED_AT_MS: u64 = 1_780_000_000_000;

fn open(database: &std::path::Path) -> Connection {
    let connection = Connection::open(database).unwrap();
    connection.busy_timeout(Duration::from_secs(10)).unwrap();
    connection
}

/// The stored row of the switch and the number of audit rows about it.
fn stored(database: &std::path::Path) -> (Option<(i64, i64, i64)>, i64) {
    let connection = open(database);
    let row = connection
        .query_row(
            "SELECT enabled,policy_revision,updated_at FROM policy_states WHERE key=?1",
            [KEY],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .unwrap();
    let audit = connection
        .query_row(
            "SELECT count(*) FROM audit_events WHERE entity_id=?1",
            [KEY],
            |row| row.get(0),
        )
        .unwrap();
    (row, audit)
}

#[test]
fn at_gui_03_registered_sweep_switch_set_returns_revision_exhausted_and_changes_nothing() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());
    let database = daemon.fixture.database.clone();
    open(&database)
        .execute(
            "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at)
             VALUES(?1,1,?2,'sweep.switch.v1',?3)",
            rusqlite::params![KEY, MAX_SAFE_INTEGER as i64, SEEDED_AT_MS as i64],
        )
        .unwrap();
    let seeded = GovernorSwitchState {
        key: GovernorSwitchKey::SweeperDocker,
        enabled: true,
        revision: MAX_SAFE_INTEGER,
        updated_at_ms: Some(SEEDED_AT_MS),
    };
    assert_eq!(switch_get(&app, KEY), seeded);
    let before = stored(&database);
    assert_eq!(
        before,
        (Some((1, MAX_SAFE_INTEGER as i64, SEEDED_AT_MS as i64)), 0)
    );

    let mutation_id = format!("{MAX_SAFE_INTEGER}-{:032x}", 0x5eed_u32);
    let reply: GovernorMutationResult = call(
        &app,
        "sweep_switch_set",
        json!({"request": {
            "key": KEY,
            "enabled": false,
            "expected_revision": MAX_SAFE_INTEGER,
            "mutation_id": mutation_id,
        }}),
    );
    assert_eq!(
        reply,
        GovernorMutationResult::Rejected {
            mutation_id,
            switch: seeded.clone(),
            reason: GovernorRejectionReason::RevisionExhausted,
        }
    );

    // Nothing changed: read back through the registered command and storage.
    assert_eq!(switch_get(&app, KEY), seeded);
    assert_eq!(stored(&database), before);
}
