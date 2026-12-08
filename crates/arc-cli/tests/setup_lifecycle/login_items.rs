//! Switch-catalogue Lane B (`meter.enabled`, `startup.daemon`,
//! `startup.desktop`; contract `.arc-verify/switch-catalogue/contract.md`)
//! through built `arcctl` and a real `arc-daemon` in the [`Rig`]: cleared
//! environment, temporary HOME, explicit PATH, socket, database and
//! launchctl-stub paths, LLVM_PROFILE_FILE; never the account's
//! LaunchAgents or launchctl domain. Lane B owns this file in wave 2.
//!
//! Before any install: `setup status --json` reports both login items with
//! no plist, the Lane B keys are served at their SRS 15.5 default, `meter
//! measurement` reports measuring, and a `startup.*` change is refused as
//! LOGIN_ITEM_UNAVAILABLE (no login item to control) with the stored switch
//! unchanged and no launchctl call. Children: [`meter`] (`meter.enabled`)
//! and [`startup`] (`startup.daemon`, `startup.desktop` after install).
use crate::{
    coordination,
    policy_daemon::{Mode, PolicyDaemon},
    rig::Rig,
};
use serde_json::json;

#[test]
fn switch_catalogue_seam_lane_b_login_items_keys_and_measurement_before_install() {
    let _serial = coordination::serial();
    let rig = Rig::new(PolicyDaemon::prepare(Mode::Production));
    let status = rig.arcctl(&["setup", "status", "--json"]);
    assert!(status.status.success(), "{status:?}");
    let status: serde_json::Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(status["mode"], "not_installed");
    assert_eq!(
        status["login_items"],
        json!({"daemon": {"label": "dev.arc.daemon", "plist_installed": false},
               "desktop": {"label": "dev.arc.desktop", "plist_installed": false}})
    );

    let stub = rig.daemon.bin.join("launchctl");
    let rig = Rig {
        daemon: rig.daemon.with_env("ARC_LAUNCHCTL", stub).start(),
        log: rig.log,
    };
    for key in ["meter.enabled", "startup.daemon", "startup.desktop"] {
        assert_eq!(
            rig.daemon.json(&["switch", "get", key]),
            json!({"key": key, "enabled": true, "revision": 0}),
            "{key}"
        );
    }
    assert_eq!(
        rig.daemon.json(&["meter", "measurement"]),
        json!({"schema_version": 1, "enabled": true, "paused_since_ms": null})
    );
    for key in ["startup.daemon", "startup.desktop"] {
        let reply = rig.daemon.json(&["switch", "set", key, "off"]);
        assert_eq!(reply["status"], "REJECTED", "{key}: {reply}");
        assert_eq!(reply["reason"], "LOGIN_ITEM_UNAVAILABLE", "{key}: {reply}");
        assert_eq!(
            rig.daemon.json(&["switch", "get", key]),
            json!({"key": key, "enabled": true, "revision": 0}),
            "{key}"
        );
        assert!(rig.daemon.policy_changes(key).is_empty(), "{key}");
    }
    assert!(
        rig.launchctl_calls().is_empty(),
        "{:?}",
        rig.launchctl_calls()
    );
}

#[path = "login_items_meter.rs"]
mod meter;
#[path = "login_items_startup.rs"]
mod startup;
