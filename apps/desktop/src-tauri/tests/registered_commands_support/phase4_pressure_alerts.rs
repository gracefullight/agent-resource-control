//! Phase 4 traffic polish (contract wave 1; Lane C, task-4 owns this file
//! in wave 2) against a real resident daemon, through the registered Tauri
//! commands only (MockRuntime IPC, production `DesktopBridge`).
//!
//! Seam: `meter_pressure_alerts` is registered and carries the daemon's
//! typed reply, and `policy_switch_get` serves
//! `notifications.critical_pressure` at its SRS 15.5 default (ON, revision
//! 0). No pressure transition is observed here.
use super::sweep_daemon::{call, SweepDaemon};
use super::*;
use arc_ipc::{
    governor::GovernorSwitchReadResult,
    meter::pressure_alerts::{PressureAlerts, SCHEMA_VERSION},
};

#[test]
fn phase4_pressure_alert_command_and_switch_are_registered_and_typed() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());

    let alerts: PressureAlerts = call(&app, "meter_pressure_alerts", json!({}));
    assert_eq!(alerts.schema_version, SCHEMA_VERSION);
    assert!(alerts.enabled);
    assert!(alerts.is_valid());

    let read: GovernorSwitchReadResult = call(
        &app,
        "policy_switch_get",
        json!({ "key": "notifications.critical_pressure" }),
    );
    assert!(read.switch.enabled);
    assert_eq!(read.switch.revision, 0);
    assert!(app.invoke("meter_pressure_alert", json!({})).is_err());
}

/// `notifications.critical_pressure` end to end through the registered
/// commands: with the switch ON, the daemon's observer records one alert on
/// the injected transition to Critical and `meter_pressure_alerts` serves
/// it (cleared once pressure is Normal again); switched OFF through
/// `policy_switch_set`, the read reports the committed OFF and keeps the
/// earlier alert readable (OFF recording nothing is the arcctl test's
/// `critical_pressure_off_records_no_alert_and_on_again_records_the_next`).
/// Only memory alerts are asserted: disk
/// pressure comes from this host's real filesystem.
#[test]
fn phase4_pressure_alert_is_served_through_the_registered_bridge_command() {
    use arc_ipc::{
        governor::GovernorMutationResult,
        meter::pressure_alerts::{AlertResource, PressureAlert},
    };
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare_pressure().start();
    let app = App::new(daemon.bridge());
    let memory = |app: &App| -> (bool, Vec<PressureAlert>) {
        let read: PressureAlerts = call(app, "meter_pressure_alerts", json!({}));
        assert!(read.is_valid());
        let alerts = read
            .alerts
            .into_iter()
            .filter(|a| a.resource == AlertResource::Memory)
            .collect();
        (read.enabled, alerts)
    };
    assert_eq!(memory(&app), (true, Vec::new()));
    daemon.set_pressure("Critical");
    let alert =
        super::sweep_daemon::wait_for("a Critical alert", || memory(&app).1.into_iter().next());
    assert_eq!(alert.cleared_at_ms, None);
    daemon.set_pressure("Normal");
    let cleared = super::sweep_daemon::wait_for("the alert cleared", || {
        memory(&app)
            .1
            .into_iter()
            .find(|a| a.cleared_at_ms.is_some())
    });
    assert_eq!(
        (cleared.id, cleared.transition_at_ms),
        (alert.id, alert.transition_at_ms)
    );

    let request = json!({"request": {
        "key": "notifications.critical_pressure",
        "enabled": false,
        "expected_revision": 0,
        "mutation_id": format!("0-{}", "c".repeat(32)),
    }});
    let committed: GovernorMutationResult = call(&app, "policy_switch_set", request);
    assert!(
        matches!(
            committed,
            GovernorMutationResult::Committed { changed: true, .. }
        ),
        "{committed:?}"
    );
    let (enabled, alerts) = memory(&app);
    assert!(!enabled);
    assert_eq!(alerts.len(), 1, "earlier alerts stay readable: {alerts:?}");
}

/// NFR-020: the WebView relabels the tray through the registered
/// `tray_set_labels` command with its resolved catalog; invalid labels are
/// refused and leave the accepted ones unchanged.
#[test]
fn phase4_tray_labels_are_set_through_the_registered_command() {
    use arc_desktop::tray_labels::TrayLabelState;
    use tauri::Manager;
    let app = App::new(DesktopBridge::from_socket_path(PathBuf::from(
        "/nonexistent/arc.sock",
    )));
    let korean = json!({"labels": {
        "open_dashboard": "대시보드 열기",
        "quit_desktop": "데스크톱 종료 (데몬은 계속 실행)",
        "tooltip": "Agent Resource Control",
    }});
    assert!(app.invoke("tray_set_labels", korean).is_ok());
    let applied = app._app.state::<TrayLabelState>().applied().unwrap();
    assert_eq!(applied.open_dashboard, "대시보드 열기");
    for refused in [
        json!({"labels": {"open_dashboard": "", "quit_desktop": "q", "tooltip": "t"}}),
        json!({"labels": {"open_dashboard": "o\u{7}", "quit_desktop": "q", "tooltip": "t"}}),
        json!({"labels": {"open_dashboard": "o", "quit_desktop": "q"}}),
        json!({"labels": {"open_dashboard": "o", "quit_desktop": "q", "tooltip": "t", "x": "y"}}),
    ] {
        assert!(
            app.invoke("tray_set_labels", refused.clone()).is_err(),
            "{refused}"
        );
    }
    let unchanged = app._app.state::<TrayLabelState>().applied().unwrap();
    assert_eq!(unchanged, applied);
}
