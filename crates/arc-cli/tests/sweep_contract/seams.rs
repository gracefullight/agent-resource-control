use crate::{coordination, sweep_daemon::SweepDaemon};
use arc_ipc::{
    client::identity::{ClientRole, OPERATION_DECLARE},
    plugins::VendorId,
    sweep::docker::UnavailableReason,
    Request, STATUS_OK,
};
use serde_json::json;

/// Lane A seam: the dependency switch round-trips on the existing switch
/// route, `sweeper.project_roots` is refused there, and with zero roots
/// the roots list, a pass and the Activity read are empty.
#[test]
fn seam_lane_a_switch_route_roots_list_and_zero_root_pass() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let read = daemon.json(&["switch", "get", "sweeper.dependency_dirs"]);
    assert_eq!(
        read,
        json!({"key": "sweeper.dependency_dirs", "enabled": false, "revision": 0})
    );
    let on = daemon.arcctl(&["switch", "set", "sweeper.dependency_dirs", "on"]);
    assert!(on.status.success(), "{on:?}");
    assert_eq!(
        SweepDaemon::stdout(&on),
        "sweeper.dependency_dirs on · revision 1\n"
    );
    let read = daemon.json(&["switch", "get", "sweeper.dependency_dirs"]);
    assert_eq!(
        (read["enabled"].clone(), read["revision"].clone()),
        (json!(true), json!(1))
    );
    let refused = daemon.arcctl(&["switch", "set", "sweeper.project_roots", "on"]);
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).starts_with("INVALID_REQUEST"),
        "{refused:?}"
    );
    // Contract fields only, one by one: the rest of the result is Lane A's.
    let roots = daemon.json(&["sweep", "roots", "list"]);
    assert_eq!(roots["roots"], json!([]), "{roots}");
    assert_eq!(roots["project_roots_enabled"], false, "{roots}");
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "project"]);
    assert_eq!(run["result"]["deleted"], 0, "{run}");
    assert_eq!(run["result"]["reclaimed_bytes"], 0, "{run}");
    let history = daemon.json(&["sweep", "history"]);
    assert_eq!(history["entries"], json!([]), "{history}");
    // No target is active: the derived health stays off.
    let status = SweepDaemon::stdout(&daemon.arcctl(&["status"]));
    assert!(status.ends_with("Protocol: 1. Sweeper off.\n"), "{status}");
    let doctor = SweepDaemon::stdout(&daemon.arcctl(&["doctor"]));
    assert!(
        doctor.contains("Sweeper off. Schema compatible. Version 23."),
        "{doctor}"
    );
}

/// Lane B seam and safety default: with no configured docker executable,
/// a `docker` on PATH is never run and the reason is readable.
#[test]
fn seam_lane_b_unconfigured_docker_is_unavailable_without_path_lookup() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    let marker = prepared.fixture.root.join("docker-was-run");
    prepared.stub(
        "docker",
        &format!("#!/bin/sh\necho \"$@\" >> '{}'\n", marker.display()),
    );
    let daemon = prepared.start();
    let status = daemon.json(&["sweep", "docker", "status"]);
    assert_eq!(status["available"], false);
    assert_eq!(status["reason"], "not_configured");
    assert_eq!(
        status["message"],
        UnavailableReason::NotConfigured.message()
    );
    let human = SweepDaemon::stdout(&daemon.arcctl(&["sweep", "docker", "status"]));
    assert!(
        human.contains(UnavailableReason::NotConfigured.message()),
        "{human}"
    );
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "docker"]);
    assert!(run["result"]["gate"].is_string(), "{run}");
    assert_eq!(run["result"]["deleted"], 0, "{run}");
    assert!(
        !marker.exists(),
        "the daemon never runs a docker found on PATH"
    );
}

/// Lane C seam and safety default: no endpoint is configured, the status
/// says so, and `telemetry.enabled` OFF commits on the switch route.
#[test]
fn seam_lane_c_telemetry_status_and_off_on_the_switch_route() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    // Contract fields only: the queue may hold Lane C's events while ON.
    let status = daemon.json(&["sweep", "telemetry", "status"]);
    assert_eq!(status["enabled"], true, "{status}");
    assert_eq!(status["endpoint_configured"], false, "{status}");
    let off = daemon.arcctl(&["switch", "set", "telemetry.enabled", "off"]);
    assert!(off.status.success(), "{off:?}");
    let status = daemon.json(&["sweep", "telemetry", "status"]);
    assert_eq!(status["enabled"], false, "{status}");
    assert_eq!(
        status["queued_events"], 0,
        "OFF discards the queue: {status}"
    );
}

/// A connection that declared an adapter role may read but may not
/// register a root or start a pass.
#[test]
fn an_adapter_role_cannot_register_roots_or_start_a_pass() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let mut stream = std::os::unix::net::UnixStream::connect(daemon.socket()).unwrap();
    let mut send = |operation: &str, payload: serde_json::Value| {
        let mut request = Request::new(format!("seam-{operation}"), operation);
        request.payload = payload;
        arc_ipc::exchange(&mut stream, &request).unwrap()
    };
    let role = ClientRole::Adapter {
        vendor: VendorId::ClaudeCode,
    };
    assert_eq!(
        send(OPERATION_DECLARE, json!({"role": role})).status,
        STATUS_OK
    );
    let list = send("sweep.roots", json!({"action": "list"}));
    assert_eq!(list.status, STATUS_OK, "{list:?}");
    for (operation, payload) in [
        (
            "sweep.roots",
            json!({"action": "add", "path": "/tmp/arc-adapter-root"}),
        ),
        ("sweep.run", json!({"kind": "project"})),
    ] {
        let refused = send(operation, payload);
        assert_eq!(
            refused.error.unwrap().code,
            "UNTRUSTED_ADAPTER",
            "{operation}"
        );
    }
}
