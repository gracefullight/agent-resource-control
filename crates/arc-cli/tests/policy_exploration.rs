//! Phase 4 learning-and-foreground Lane B (task-2b): the constrained bandit
//! (POL-011), the exploration budget and policy version rollback (POL-012),
//! host profiles (POL-014 item 2) and learned rebuild costs (POL-009),
//! through built `arcctl` and a real daemon. Wave-1 seam: schema 19 serves
//! the existing adaptive window read and the negotiated rollback.
//!
//! Named tests (submodules): `bandit` (POL-011 item 1, POL-012 item 1),
//! `rollback` (POL-012 item 2 continued by POL-014 item 2, and the older
//! daemon) and `rebuild` (POL-009 item 1), each with the SRS 11.6
//! Safety Envelope bullets for its learned decision. Thresholds, budgets,
//! seeds and host profiles come only from the explicit tuning file; only
//! memory pressure and swap are injected; every job, measurement, permit and
//! decision is production code, and outcomes are read from recorded rows.
#![cfg(unix)]
#[path = "policy_exploration/bandit.rs"]
mod bandit;
#[path = "sweep_caches/rig.rs"]
mod cache_rig;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "sweep_project/lab.rs"]
mod lab;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "policy_exploration/rebuild.rs"]
mod rebuild;
#[allow(dead_code)]
#[path = "policy_exploration/rig.rs"]
mod rig;
#[path = "policy_exploration/rollback.rs"]
mod rollback;
#[allow(dead_code)]
#[path = "policy_adaptive/rows.rs"]
mod rows;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use policy_daemon::{Mode, PolicyDaemon};
use serde_json::{json, Value};

/// Contract seam: on schema 19 the adaptive window read still answers, and
/// `arcctl policy rollback` reaches the daemon's compare-and-set: with no
/// learned version recorded (version 0) nothing can roll back and no row
/// is written.
#[test]
fn seam_schema_19_serves_windows_and_the_rollback_compare_and_set() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    // Schema 19 is applied (a later migration may follow it).
    let applied = daemon
        .rows("SELECT count(*) AS n FROM schema_migrations WHERE id='0019_policy_exploration'");
    assert_eq!(applied[0], json!({"n": 1}), "{applied:?}");
    let windows: Value = daemon.json(&["policy", "windows"]);
    assert_eq!(windows["schema_version"], 1, "{windows}");
    assert_eq!(windows["learning_enabled"], true);
    assert_eq!(windows["adaptive_enabled"], true);
    assert!(windows["windows"].is_array());
    let rollback: Value = daemon.json(&["policy", "rollback", "--expected-version", "0"]);
    assert_eq!(
        rollback,
        json!({"status": "NO_PREVIOUS_VERSION", "current_version": 0})
    );
    let rows = daemon.rows(
        "SELECT (SELECT count(*) FROM policy_versions) AS versions,
         (SELECT count(*) FROM audit_events WHERE event_type='policy.changed') AS changes",
    );
    assert_eq!(rows[0], json!({"versions": 0, "changes": 0}));
}
