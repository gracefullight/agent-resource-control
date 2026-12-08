//! Phase 4 traffic polish Lane C (task-4): `notifications.critical_pressure`
//! (SRS 15.5 L2154) through built `arcctl` and a real daemon
//! (`arc-pressure-daemon-fixture`, injected memory pressure only).
//! Contract: `.arc-verify/phase-4-traffic-polish/contract.md`.
//!
//! The switch is served on the existing switch route at its default (ON,
//! revision 0) with compare-and-set and one `policy.changed` row per change.
//! With it ON, a transition of the injected memory pressure to Critical
//! records one alert (and one `resource.pressure.alert` audit row, reason
//! `pressure_alert`), deduplicated across repeated samples and a daemon
//! restart during the same Critical period, and cleared when pressure leaves
//! Critical. With it OFF, nothing is recorded. Only memory alerts are
//! asserted: disk pressure comes from this host's real filesystem.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

/// Switch catalogue `meter.enabled` item 3: pressure admission while paused.
#[path = "pressure_alerts/meter_paused.rs"]
mod meter_paused;

use policy_daemon::{eventually, Mode, PolicyDaemon};
use serde_json::{json, Value};

const KEY: &str = "notifications.critical_pressure";

#[test]
fn seam_the_switch_defaults_on_and_the_alert_read_answers() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Pressure).start();
    assert_eq!(
        daemon.json(&["switch", "get", KEY]),
        json!({"key": KEY, "enabled": true, "revision": 0})
    );
    let alerts = daemon.json(&["meter", "pressure-alerts"]);
    assert_eq!(alerts["schema_version"], 1, "{alerts}");
    assert_eq!(alerts["enabled"], true);
    assert!(alerts["alerts"].is_array(), "{alerts}");
    // Switch-catalogue contract: `notifications.cleanup` is accepted on the
    // same route, default ON at revision 0, and a set is a receipt-less
    // compare-and-set on the revision just read.
    let cleanup = "notifications.cleanup";
    assert_eq!(
        daemon.json(&["switch", "get", cleanup]),
        json!({"key": cleanup, "enabled": true, "revision": 0})
    );
    let set = daemon.json(&["switch", "set", cleanup, "off"]);
    assert_eq!(set["status"], "COMMITTED", "{set}");
    assert_eq!(set["changed"], true, "{set}");
    assert_eq!(set["replayed"], false, "{set}");
    assert_eq!(
        set["switch"]["revision"], 1,
        "the CAS base was revision 0: {set}"
    );
    assert_eq!(
        daemon.rows("SELECT count(*) AS n FROM governor_mutation_receipts")[0]["n"],
        0,
        "no receipt is written for a catalogue key"
    );
    assert_eq!(daemon.policy_changes(cleanup).len(), 1);
}

/// Memory alerts of `arcctl meter pressure-alerts --json`, newest first.
fn memory_alerts(daemon: &PolicyDaemon) -> (bool, Vec<Value>) {
    let reply = daemon.json(&["meter", "pressure-alerts"]);
    let alerts = reply["alerts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|alert| alert["resource"] == "memory")
        .cloned()
        .collect();
    (reply["enabled"].as_bool().unwrap(), alerts)
}

fn alert_audits(daemon: &PolicyDaemon) -> Vec<Value> {
    daemon.rows(
        "SELECT json_extract(payload_redacted_json,'$.reason') AS reason,
                json_extract(payload_redacted_json,'$.alert_id') AS alert_id
         FROM audit_events WHERE event_type='resource.pressure.alert' AND entity_id='memory'
         ORDER BY rowid",
    )
}

/// `resource.pressure` rows for memory at `level`: the daemon's pressure
/// observer committed a reading at that level (one row per transition).
fn pressure_rows(daemon: &PolicyDaemon, level: &str) -> usize {
    daemon.rows(&format!(
        "SELECT count(*) AS n FROM audit_events WHERE event_type='resource.pressure'
             AND entity_id='memory' AND json_extract(payload_redacted_json,'$.level')='{level}'"
    ))[0]["n"]
        .as_u64()
        .unwrap() as usize
}

#[test]
fn critical_pressure_on_records_one_deduplicated_alert_and_clears_it() {
    let _serial = coordination::serial();
    let mut daemon = PolicyDaemon::prepare(Mode::Pressure).start();
    assert_eq!(memory_alerts(&daemon), (true, Vec::new()));
    daemon.set_pressure("Critical");
    let (_, alerts) = eventually(
        "one Critical memory alert",
        || memory_alerts(&daemon),
        |(_, alerts)| !alerts.is_empty(),
    );
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    let alert = alerts[0].clone();
    assert_eq!(alert["level"], "critical");
    assert!(alert["cleared_at_ms"].is_null(), "{alert}");
    let audits = alert_audits(&daemon);
    assert_eq!(
        audits,
        [json!({"reason": "pressure_alert", "alert_id": alert["id"]})]
    );

    // Restart during the same Critical period: the new daemon observes
    // Critical again (its pressure observer records the reading anew), but
    // the open alert deduplicates it. Leaving Critical then clears it; the
    // clear is written after that observation, so the read below has seen it.
    daemon.stop();
    // The runtime report is created anew by each start.
    std::fs::remove_file(daemon.fixture.root.join("runtime.json")).unwrap();
    let daemon = daemon.start();
    eventually(
        "the restarted observer saw Critical",
        || pressure_rows(&daemon, "critical"),
        |rows| *rows >= 2,
    );
    daemon.set_pressure("Normal");
    let (enabled, alerts) = eventually(
        "the alert cleared",
        || memory_alerts(&daemon),
        |(_, alerts)| alerts.iter().any(|a| !a["cleared_at_ms"].is_null()),
    );
    assert!(enabled);
    assert_eq!(alerts.len(), 1, "deduplicated: {alerts:?}");
    assert_eq!(alerts[0]["id"], alert["id"]);
    assert_eq!(alerts[0]["transition_at_ms"], alert["transition_at_ms"]);
    assert!(
        alerts[0]["cleared_at_ms"].as_u64().unwrap() >= alert["transition_at_ms"].as_u64().unwrap()
    );
    assert_eq!(alert_audits(&daemon).len(), 1);
}

#[test]
fn critical_pressure_off_records_no_alert_and_on_again_records_the_next() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Pressure).start();
    let off = daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(off["switch"]["enabled"], false, "{off}");
    assert_eq!(off["switch"]["revision"], 1, "{off}");
    daemon.set_pressure("Critical");
    eventually(
        "the observer saw Critical while OFF",
        || pressure_rows(&daemon, "critical"),
        |rows| *rows >= 1,
    );
    // A later reading proves the Critical one was handled in full.
    daemon.set_pressure("Warning");
    eventually(
        "the observer saw Warning while OFF",
        || pressure_rows(&daemon, "warning"),
        |rows| *rows >= 1,
    );
    assert_eq!(memory_alerts(&daemon), (false, Vec::new()));
    assert!(alert_audits(&daemon).is_empty());

    let on = daemon.json(&["switch", "set", KEY, "on"]);
    assert_eq!(on["switch"]["enabled"], true, "{on}");
    assert_eq!(
        daemon.policy_changes(KEY),
        [
            json!({"before": 1, "after": 0}),
            json!({"before": 0, "after": 1})
        ]
    );
    daemon.set_pressure("Critical");
    let (enabled, alerts) = eventually(
        "an alert after ON",
        || memory_alerts(&daemon),
        |(_, alerts)| !alerts.is_empty(),
    );
    assert!(enabled);
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    assert_eq!(alert_audits(&daemon).len(), 1);
}
