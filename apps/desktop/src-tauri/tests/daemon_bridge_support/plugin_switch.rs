//! Lane A cases (VND-014 items 1-2): the registered desktop bridge's switch
//! against a real resident daemon: `plugins_switch_set` changes exactly one
//! vendor, writes one `policy.changed` audit row with before and after
//! values, and the catalogue's `enabled` field then reads it back.
//!
//! The daemon starts with a cleared environment, a temporary HOME, explicit
//! socket and database paths, `ARC_PLUGINS_SYSTEM_ROOT` set to an empty
//! fixture directory and an explicit PATH of an empty fixture directory, so
//! no real vendor installation or host configuration is read.
use super::{daemon_bridge_support::binary, meter_router::Router, native, serialization};
use arc_desktop::bridge::DesktopBridge;
use arc_ipc::plugins::switch as wire;
use serde_json::{json, Value};
use std::{
    fs,
    process::{Command, Stdio},
};

fn enabled(router: &Router) -> Vec<(String, Value)> {
    let record = router.call("plugins_list", json!({})).unwrap()["data"].clone();
    record["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|vendor| {
            (
                vendor["descriptor"]["vendor_id"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                vendor["enabled"].clone(),
            )
        })
        .collect()
}

fn policy_changed(fixture: &native::Fixture, home: &std::path::Path) -> Vec<Value> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .env("HOME", home)
        .args([
            "-readonly",
            fixture.database.to_str().unwrap(),
            "SELECT payload_redacted_json FROM audit_events WHERE event_type='policy.changed' ORDER BY rowid",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = native::OwnedChild::new(command.spawn().unwrap())
        .wait_with_output()
        .expect("sqlite3 watchdog");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn plugin_switch_registered_bridge_changes_one_vendor_through_the_real_daemon() {
    let _serial = serialization::serial();
    let fixture = native::Fixture::with_binary(binary("arc-daemon"));
    let root = fixture.root.clone();
    let (home, bin, system) = (root.join("home"), root.join("bin"), root.join("system"));
    for directory in [&home, &bin, &system] {
        fs::create_dir_all(directory).unwrap();
    }
    let mut command = fixture.command();
    command.env_clear();
    fixture.configure(&mut command);
    command
        .env("HOME", &home)
        .env("TMPDIR", &root)
        .env("PATH", &bin)
        .env("ARC_PLUGINS_SYSTEM_ROOT", &system);
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    let mut daemon = native::OwnedChild::new(command.spawn().unwrap());
    fixture.wait_for(&mut daemon, "arc-daemon ready.");
    let router = Router::new(DesktopBridge::from_socket_path(fixture.socket.clone()));

    // Every switch is ON by default and observed; a vendor without a switch
    // is never shown a guessed value.
    let has_switch = |id: &str| wire::SWITCHABLE.iter().any(|v| v.as_str() == id);
    for (id, value) in enabled(&router) {
        if has_switch(&id) {
            assert_eq!(
                value,
                json!({"availability": "observed", "value": true}),
                "{id}"
            );
        } else {
            assert_eq!(value["availability"], "unavailable", "{id}");
        }
    }

    let reply = router
        .call(
            "plugins_switch_set",
            json!({"request": {"vendor": "cursor", "enabled": false}}),
        )
        .unwrap();
    let request = wire::SetPluginSwitchRequest {
        vendor: arc_ipc::plugins::VendorId::Cursor,
        enabled: false,
    };
    let mutation = wire::decode_mutation(&reply["data"], &request).unwrap();
    assert!(mutation.changed && mutation.before && !mutation.after);
    assert!(reply["received_at_ms"].as_u64().is_some(), "{reply}");
    for (id, value) in enabled(&router) {
        if id == "cursor" {
            assert_eq!(value, json!({"availability": "observed", "value": false}));
        } else if has_switch(&id) {
            assert_eq!(
                value,
                json!({"availability": "observed", "value": true}),
                "{id}"
            );
        }
    }
    let rows = policy_changed(&fixture, &home);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["key"], "plugins.cursor.enabled");
    assert_eq!(rows[0]["before"]["enabled"], true);
    assert_eq!(rows[0]["after"]["enabled"], false);

    // Setting the current value changes and audits nothing; a request
    // naming no catalogue vendor is refused before the daemon is asked.
    let again = router
        .call(
            "plugins_switch_set",
            json!({"request": {"vendor": "cursor", "enabled": false}}),
        )
        .unwrap();
    assert_eq!(again["data"]["changed"], false);
    assert!(router
        .call(
            "plugins_switch_set",
            json!({"request": {"vendor": "not-a-vendor", "enabled": false}}),
        )
        .is_err());
    assert_eq!(policy_changed(&fixture, &home).len(), 1);

    let back = router
        .call(
            "plugins_switch_set",
            json!({"request": {"vendor": "cursor", "enabled": true}}),
        )
        .unwrap();
    assert_eq!(back["data"]["before"], false);
    assert_eq!(back["data"]["after"], true);
    assert_eq!(policy_changed(&fixture, &home).len(), 2);
    daemon.stop(libc::SIGTERM);
}
