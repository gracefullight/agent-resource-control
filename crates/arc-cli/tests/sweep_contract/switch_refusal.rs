//! AT-GUI-03 item 2 (phase-3-closeout Lane C): the daemon's production
//! compare-and-set refusal REJECTED/REVISION_EXHAUSTED through built
//! `arcctl` against a real daemon. The switch revision is seeded to the
//! largest safe integer through fixture storage; a write of a different
//! value is then refused by `policy.set_switch` itself. The stored value,
//! the revision and the switch's audit rows stay unchanged, read both
//! through `arcctl switch get` and through storage, and the printed message
//! names the real cause.
use crate::{child_watchdog, coordination, sweep_daemon::SweepDaemon};
use arc_ipc::governor::MAX_SAFE_INTEGER;
use serde_json::{json, Value};
use std::{path::Path, process::Command};

const KEY: &str = "sweeper.docker";
const SEEDED_AT_MS: u64 = 1_780_000_000_000;

fn sqlite(database: &Path, readonly: bool, sql: &str) -> Vec<u8> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command.env_clear();
    if readonly {
        command.args(["-readonly", "-json"]);
    }
    command
        .args(["-cmd", ".timeout 10000"])
        .arg(database)
        .arg(sql);
    let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
    assert!(output.status.success(), "{output:?}");
    output.stdout
}

/// The stored row of the switch plus every audit row about it.
fn stored(database: &Path) -> (Value, Value) {
    let row: Value = serde_json::from_slice(&sqlite(
        database,
        true,
        &format!("SELECT enabled,policy_revision,updated_at FROM policy_states WHERE key='{KEY}'"),
    ))
    .unwrap();
    let audit: Value = serde_json::from_slice(&sqlite(
        database,
        true,
        &format!("SELECT count(*) AS rows FROM audit_events WHERE entity_id='{KEY}'"),
    ))
    .unwrap();
    (row, audit)
}

#[test]
fn at_gui_03_revision_exhausted_refusal_through_arcctl_leaves_value_revision_and_audit_unchanged() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let database = daemon.fixture.database.clone();
    sqlite(
        &database,
        false,
        &format!(
            "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at)
             VALUES('{KEY}',1,{MAX_SAFE_INTEGER},'sweep.switch.v1',{SEEDED_AT_MS})"
        ),
    );
    let seeded = json!({"key": KEY, "enabled": true, "revision": MAX_SAFE_INTEGER, "updated_at_ms": SEEDED_AT_MS});
    assert_eq!(daemon.json(&["switch", "get", KEY]), seeded);
    let before = stored(&database);
    assert_eq!(
        before,
        (
            json!([{"enabled": 1, "policy_revision": MAX_SAFE_INTEGER, "updated_at": SEEDED_AT_MS}]),
            json!([{"rows": 0}])
        )
    );

    // Human output: the committed value, then the real cause on stderr.
    let refused = daemon.arcctl(&["switch", "set", KEY, "off"]);
    assert!(!refused.status.success(), "{refused:?}");
    assert_eq!(
        SweepDaemon::stdout(&refused),
        format!("{KEY} on · revision {MAX_SAFE_INTEGER}\n")
    );
    let stderr = String::from_utf8(refused.stderr.clone()).unwrap();
    assert!(
        stderr.starts_with("SWITCH_REJECTED: REVISION_EXHAUSTED: ARC can no longer record changes to this switch; nothing was changed"),
        "{stderr}"
    );
    assert!(!stderr.contains("changed elsewhere"), "{stderr}");
    assert!(!stderr.contains("try again"), "{stderr}");

    // JSON output: the daemon's own refusal record.
    let json = daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(json["status"], "REJECTED", "{json}");
    assert_eq!(json["reason"], "REVISION_EXHAUSTED", "{json}");
    assert_eq!(json["switch"], seeded, "{json}");

    // Nothing changed: the value, the revision and the audit trail.
    assert_eq!(daemon.json(&["switch", "get", KEY]), seeded);
    assert_eq!(stored(&database), before);
}
