//! Phase 5 (contract wave 1, frozen): the registered `power_state`,
//! `daemon_capabilities` and `setup_status` commands send exactly their
//! fixed daemon operation with an empty payload, carry a valid typed reply
//! verbatim and refuse a reply the shared `arc_ipc` decoder rejects.
//! Socket replies are deterministic fixtures, not real-daemon acceptance.
use super::*;

fn served(command: &str, operation: &'static str, reply: Value) -> Result<Value, Value> {
    let peer = Peer::new(1, move |stream, request| {
        assert_eq!(request.operation, operation);
        assert_eq!(request.payload, json!({}));
        arc_ipc::write_response(stream, &Response::ok(request.request_id, reply.clone())).unwrap();
    });
    App::new(peer.bridge()).invoke(command, json!({}))
}

#[test]
fn phase5_reads_send_their_fixed_operation_and_validate_the_reply() {
    let power = json!({"schema_version": 1, "source": "ac", "low_power_mode": "off",
        "thermal_pressure": "nominal", "sampled_at_ms": 10});
    let capabilities = json!({"schema_version": 1, "platform": "macos", "resource_control": {
        "hard_ram_limit": "unsupported", "hard_process_group_limit": "unsupported",
        "process_group_control": "partial", "admission_priority_control": "supported"}});
    let setup = json!({"schema_version": 1, "mode": "least_privilege",
        "reduced": ["login_service"], "reason": "flag",
        "recovery_command": arc_ipc::setup::RECOVERY_COMMAND});
    let cases = [
        (
            "power_state",
            arc_ipc::power::OPERATION_POWER_STATE,
            power.clone(),
        ),
        (
            "daemon_capabilities",
            arc_ipc::resource_control::OPERATION_CAPABILITIES,
            capabilities.clone(),
        ),
        (
            "setup_status",
            arc_ipc::setup::OPERATION_SETUP_STATUS,
            setup.clone(),
        ),
    ];
    for (command, operation, reply) in cases {
        let value = served(command, operation, reply.clone()).unwrap();
        assert_eq!(
            value,
            json!({"data": reply, "received_at_ms": RECEIVED}),
            "{command}"
        );
    }

    let mut no_battery_zero = power;
    no_battery_zero["source"] = json!("unsupported");
    no_battery_zero["battery_percent"] = json!(0);
    let mut partial_hard_limit = capabilities;
    partial_hard_limit["resource_control"]["hard_ram_limit"] = json!("partial");
    let mut reduced_without_reason = setup;
    reduced_without_reason["reason"] = Value::Null;
    for (command, operation, reply) in [
        (
            "power_state",
            arc_ipc::power::OPERATION_POWER_STATE,
            no_battery_zero,
        ),
        (
            "daemon_capabilities",
            arc_ipc::resource_control::OPERATION_CAPABILITIES,
            partial_hard_limit,
        ),
        (
            "setup_status",
            arc_ipc::setup::OPERATION_SETUP_STATUS,
            reduced_without_reason,
        ),
    ] {
        assert_eq!(
            served(command, operation, reply).unwrap_err(),
            error("invalid_reply", false),
            "{command}"
        );
    }
}
