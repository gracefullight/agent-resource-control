//! Phase 4 Lane A (task-2a): the L1 cost model and Learning OFF (POL-002,
//! POL-006, MET-028, POL-010, AT-POL-02, AT-POL-03, TRF-016) through built
//! `arcctl`, a real daemon and the offline load child
//! (`arc-load-fixture`). Statistics, audit and prediction-error rows are
//! observed directly; nothing is asserted from elapsed time.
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

#[path = "policy_learning/cost_model.rs"]
mod cost_model;
#[path = "policy_learning/rig.rs"]
mod rig;
#[path = "policy_learning/safety.rs"]
mod safety;
#[path = "policy_learning/terminal.rs"]
mod terminal;

use policy_daemon::{Mode, PolicyDaemon};
use serde_json::{json, Value};

/// The `learning.enabled` switch round trip (SRS 15.5): default ON at
/// revision 0, compare-and-set with exactly one `policy.changed` row per
/// change; `arcctl policy learning` reports the committed switch.
pub(crate) fn switch_round_trip(daemon: &PolicyDaemon, key: &str, read: &[&str], field: &str) {
    assert_eq!(
        daemon.json(&["switch", "get", key]),
        json!({"key": key, "enabled": true, "revision": 0})
    );
    assert_eq!(daemon.json(read)[field], true);
    assert!(daemon.policy_changes(key).is_empty());
    for value in ["off", "off"] {
        let set = daemon.arcctl(&["switch", "set", key, value]);
        assert!(set.status.success(), "{set:?}");
    }
    assert_eq!(daemon.json(read)[field], false);
    let set = daemon.arcctl(&["switch", "set", key, "on"]);
    assert!(set.status.success(), "{set:?}");
    let state = daemon.json(&["switch", "get", key]);
    assert_eq!(
        (&state["enabled"], &state["revision"]),
        (&json!(true), &json!(2))
    );
    assert_eq!(
        daemon.policy_changes(key),
        [
            json!({"before": 1, "after": 0}),
            json!({"before": 0, "after": 1})
        ]
    );
}

/// Contract seam: with an explicit tuning file the daemon starts,
/// `learning.enabled` round-trips on the existing switch route and the typed
/// read answers with no learned row before any job ran.
#[test]
fn seam_learning_switch_round_trips_and_the_learning_read_answers() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production)
        .with_tuning(&json!({"min_samples": 2, "adaptive_interval_ms": 1}))
        .start();
    let read: Value = daemon.json(&["policy", "learning"]);
    assert_eq!(read["schema_version"], 1, "{read}");
    assert_eq!(read["signatures"], json!([]), "{read}");
    assert_eq!(read["prediction_errors"], json!([]), "{read}");
    switch_round_trip(
        &daemon,
        "learning.enabled",
        &["policy", "learning"],
        "learning_enabled",
    );
}

/// Lane A through built `arcctl exec -- cargo`, the offline load child and
/// one injected-sample daemon (only memory pressure is injected), with
/// `traffic.adaptive` OFF so windows stay static and a 2200-millicore CPU
/// budget (the existing `ARC_TRAFFIC_CPU_BUDGET_MILLIS`). Phase 1
/// (`cost_model`): POL-002, POL-006 items 1-3, MET-028, POL-010, AT-POL-03
/// and `learning.enabled` item 3, with SRS 11.6 (c). Phase 2 (`safety`),
/// from phase 1's confident signatures: TRF-016, AT-POL-02 items 1-2 and
/// POL-006 items 4-5, with SRS 11.6 (a), (d) and (e).
#[test]
fn l1_cost_model_learning_off_and_the_safety_envelope() {
    let _serial = coordination::serial();
    let mut rig = rig::Rig::start(Mode::Pressure, &[("ARC_TRAFFIC_CPU_BUDGET_MILLIS", "2200")]);
    rig.switch("traffic.adaptive", false);
    let pending = cost_model::learns_p95_only_while_on_and_applies_it_only_when_confident(&mut rig);
    // Phase 2 starts while phase 1's last completions are folded: neither
    // the occupant nor the injected Critical reading touches a fold.
    let occupant = safety::occupy(&mut rig);
    rig.daemon.set_pressure("Critical");
    let keys = cost_model::verify(&rig, pending);
    safety::under_prediction_raises_the_reservation_and_critical_returns_admission_to_l0(
        &mut rig, &keys, occupant,
    );
}
