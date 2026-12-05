//! Phase 3 usage statistics through the registered `telemetry_status` and
//! `sweep_switch_set` commands against a real daemon with no endpoint
//! configured (AT-SWP-21 item 1): events queue, nothing leaves the daemon,
//! and OFF empties the queue.
use super::sweep_daemon::{call, switch_set, wait_for, SweepDaemon};
use super::*;
use arc_ipc::sweep::telemetry::TelemetryStatus;

fn status(app: &App) -> (bool, bool, u64) {
    let status: TelemetryStatus = call(app, "telemetry_status", json!({}));
    (
        status.enabled,
        status.endpoint_configured,
        status.queued_events,
    )
}

/// With telemetry ON and no endpoint, the daemon queues `app_started` on its
/// first cadence tick and one `switch_changed` per committed switch change:
/// exactly three events after two changes. `sweep_switch_set` of
/// `telemetry.enabled` OFF then leaves `telemetry_status` at enabled=false and
/// zero queued events, and nothing is queued while OFF. Turning it back ON
/// queues only its own `switch_changed`.
#[test]
fn telemetry_status_registered_command_shows_three_queued_events_and_off_discards_them() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());

    // No ARC_TELEMETRY_ENDPOINT: nothing is configured to send to, so
    // nothing leaves the queue. The first tick queues app_started.
    wait_for("app_started queued", || (status(&app).2 >= 1).then_some(()));
    assert_eq!(status(&app), (true, false, 1));

    // Two committed switch changes on a non-telemetry key: two events.
    switch_set(&app, "sweeper.dependency_dirs", true);
    switch_set(&app, "sweeper.dependency_dirs", false);
    assert_eq!(status(&app), (true, false, 3));

    // OFF is the last change that records nothing, and it discards the queue.
    let off = switch_set(&app, "telemetry.enabled", false);
    assert!(!off.enabled);
    assert_eq!(status(&app), (false, false, 0));

    // While OFF no event is created.
    switch_set(&app, "sweeper.dependency_dirs", true);
    assert_eq!(status(&app), (false, false, 0));

    // ON again queues its own change and nothing from before or during OFF.
    switch_set(&app, "telemetry.enabled", true);
    assert_eq!(status(&app), (true, false, 1));
}
