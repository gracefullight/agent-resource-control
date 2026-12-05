//! The `sweeper.browsers` switch's `policy.changed` audit rows, read-only
//! through sqlite3 (the contract seam test).
use crate::child_watchdog;
use serde_json::Value;
use std::{path::Path, process::Command};

pub const KEY: &str = "sweeper.browsers";

/// `policy.changed` audit rows of [`KEY`], read-only through sqlite3.
pub fn changes(database: &Path) -> Vec<Value> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-readonly", "-json", "-cmd", ".timeout 10000"])
        .arg(database)
        .arg(format!(
            "SELECT json_extract(payload_redacted_json,'$.before.enabled') AS before,
                json_extract(payload_redacted_json,'$.after.enabled') AS after
             FROM audit_events WHERE event_type='policy.changed' AND entity_id='{KEY}'
             ORDER BY rowid"
        ));
    let output = child_watchdog::output(&mut command, "sqlite3 read").unwrap();
    assert!(output.status.success(), "{output:?}");
    if output.stdout.is_empty() {
        Vec::new()
    } else {
        serde_json::from_slice(&output.stdout).unwrap()
    }
}
