//! Phase 4 learning-and-foreground Lane A (task-2a): foreground priority
//! (TRF-010 item 2, `traffic.foreground_priority`), the learned foreground
//! headroom (POL-008), expected-time backfill (TRF-022) and
//! `traffic.start_rate_control` OFF, through built `arcctl` and a real
//! daemon. Wave-1 seam: the switch exists on the policy switch route.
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

#[path = "policy_foreground/backfill.rs"]
mod backfill;
#[path = "policy_foreground/headroom.rs"]
mod headroom;
#[path = "policy_foreground/priority.rs"]
mod priority;
#[path = "policy_foreground/query.rs"]
mod query;
#[path = "policy_foreground/rig.rs"]
mod rig;
#[path = "policy_foreground/start_rate.rs"]
mod start_rate;
#[path = "policy_foreground/terminal.rs"]
mod terminal;

use policy_daemon::{Mode, PolicyDaemon};
use serde_json::{json, Value};

const KEY: &str = "traffic.foreground_priority";

/// Contract seam (`traffic.foreground_priority` items 1): default ON at
/// revision 0 on a fresh daemon, accepted by `arcctl switch get|set`, a
/// compare-and-set with exactly one `policy.changed` row per change.
#[test]
fn seam_foreground_priority_defaults_on_and_changes_by_compare_and_set() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    assert_eq!(
        daemon.json(&["switch", "get", KEY]),
        json!({"key": KEY, "enabled": true, "revision": 0})
    );
    let off: Value = daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(off["status"], "COMMITTED", "{off}");
    assert_eq!(off["switch"]["enabled"], false);
    assert_eq!(off["switch"]["revision"], 1);
    assert_eq!(daemon.policy_changes(KEY).len(), 1);
    // Setting the committed value again is no change and writes no row.
    let same: Value = daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(
        (same["changed"].clone(), same["switch"]["revision"].clone()),
        (json!(false), json!(1))
    );
    let on: Value = daemon.json(&["switch", "set", KEY, "on"]);
    assert_eq!(on["switch"]["enabled"], true);
    assert_eq!(on["switch"]["revision"], 2);
    let changes = daemon.policy_changes(KEY);
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert_eq!(changes[0], json!({"before": 1, "after": 0}));
    assert_eq!(changes[1], json!({"before": 0, "after": 1}));
}
