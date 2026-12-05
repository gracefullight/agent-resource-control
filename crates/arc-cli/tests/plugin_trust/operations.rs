//! R-016 item 3: each `DESTRUCTIVE_OPERATIONS` entry on a real daemon. A
//! connection that declared an `adapter` or `hook_exec` role is refused
//! with `UNTRUSTED_ADAPTER`, the state is unchanged and one
//! `security.denied` row names the operation and caller class. The same
//! operation succeeds from a declared `cli` or `gui` connection and from an
//! undeclared (protocol-1) one. A Cursor adapter cannot change the Codex
//! switch, and every operation the hook and hook-exec routes send stays
//! allowed on a narrowed connection.
use super::{coordination, rows, Daemon, Peer};
use arc_ipc::{
    client::identity::{self, DESTRUCTIVE_OPERATIONS},
    governor, jobs,
    plugins::switch,
};
use serde_json::{json, Value};
use std::path::Path;

/// The narrowed roles: a Cursor adapter and a Claude Code hook-exec route.
fn narrowed() -> [(Value, &'static str); 2] {
    [
        (json!({"role": "adapter", "vendor": "cursor"}), "adapter"),
        (
            json!({"role": "hook_exec", "vendor": "claude-code"}),
            "hook_exec",
        ),
    ]
}

/// The trusted roles; `None` is an undeclared, protocol-1 connection.
fn trusted() -> [Option<Value>; 3] {
    [
        Some(json!({"role": "cli"})),
        Some(json!({"role": "gui"})),
        None,
    ]
}

/// `(enabled, revision)` of the switch `operation` changes: the Codex
/// plugin switch, or the Governor switch.
fn state(socket: &Path, operation: &str) -> (bool, u64) {
    let mut peer = Peer::connect(socket);
    if operation == switch::OPERATION_SET {
        let response = peer.call(switch::OPERATION_GET, json!({"vendor": "codex"}));
        let result = response.result.expect("plugin switch read");
        (
            result["enabled"].as_bool().unwrap(),
            result["revision"].as_u64().unwrap(),
        )
    } else {
        let response = peer.call(
            governor::OPERATION_GET_SWITCH,
            json!({"key": "governor.enabled"}),
        );
        let result = response.result.expect("governor switch read");
        (
            result["switch"]["enabled"].as_bool().unwrap(),
            result["switch"]["revision"].as_u64().unwrap(),
        )
    }
}

/// The value `operation` sets.
fn target(operation: &str, current: bool) -> bool {
    match operation {
        governor::OPERATION_PAUSE => false,
        governor::OPERATION_RESUME => true,
        _ => !current,
    }
}

fn payload(operation: &str, enabled: bool, revision: u64) -> Value {
    if operation == switch::OPERATION_SET {
        json!({"vendor": "codex", "enabled": enabled})
    } else {
        json!({
            "key": "governor.enabled",
            "enabled": enabled,
            "expected_revision": revision,
            "mutation_id": format!("{revision}-{}", arc_core::process_identity::random_job_id().unwrap()),
        })
    }
}

/// Put the switch where `operation` would change it, from a trusted
/// undeclared connection.
fn arm(socket: &Path, operation: &str) {
    let (enabled, revision) = state(socket, operation);
    let wanted = target(operation, enabled);
    if wanted == enabled && operation != switch::OPERATION_SET {
        let set = governor::OPERATION_SET_SWITCH;
        let response = Peer::connect(socket).call(set, payload(set, !enabled, revision));
        assert!(response.error.is_none(), "{response:?}");
    }
}

/// `security.denied` rows for `operation` from `class`.
fn denials(database: &Path, operation: &str, class: &str) -> usize {
    rows(
        database,
        "SELECT entity_id, payload_redacted_json AS payload FROM audit_events
         WHERE event_type = 'security.denied'",
    )
    .into_iter()
    .filter(|row| {
        let payload: Value = serde_json::from_str(row["payload"].as_str().unwrap()).unwrap();
        payload["operation"] == operation
            && payload["caller_class"] == class
            && payload["error"] == identity::ERROR_UNTRUSTED_ADAPTER
            && row["entity_id"] == payload["vendor"]
    })
    .count()
}

fn exercise(operation: &str) {
    assert!(DESTRUCTIVE_OPERATIONS.contains(&operation), "{operation}");
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    let (socket, database) = (&daemon.fixture.socket, &daemon.fixture.database);
    for (role, class) in narrowed() {
        arm(socket, operation);
        let before = state(socket, operation);
        let earlier = denials(database, operation, class);
        let mut peer = Peer::declared(socket, &role);
        let wanted = target(operation, before.0);
        let response = peer.call(operation, payload(operation, wanted, before.1));
        assert_eq!(
            response.error.map(|error| error.code).as_deref(),
            Some(identity::ERROR_UNTRUSTED_ADAPTER),
            "{operation} from {role}"
        );
        assert_eq!(state(socket, operation), before, "{operation} from {role}");
        assert_eq!(denials(database, operation, class), earlier + 1, "{role}");
        // A refused connection stays usable for what the hook routes send.
        assert!(peer
            .call(switch::OPERATION_GET, json!({"vendor": "cursor"}))
            .error
            .is_none());
    }
    for role in trusted() {
        arm(socket, operation);
        let before = state(socket, operation);
        let mut peer = match &role {
            Some(role) => Peer::declared(socket, role),
            None => Peer::connect(socket),
        };
        let wanted = target(operation, before.0);
        let response = peer.call(operation, payload(operation, wanted, before.1));
        assert!(
            response.error.is_none(),
            "{operation} from {role:?}: {response:?}"
        );
        assert_eq!(
            state(socket, operation),
            (wanted, before.1 + 1),
            "{operation} from {role:?}"
        );
    }
    for (_, class) in narrowed() {
        assert_eq!(
            denials(database, operation, class),
            1,
            "{operation} {class}"
        );
    }
}

/// R-016 item 3, `plugins.switch.v1.set` (SRS §13.3 L1744): a Cursor
/// adapter and a Claude Code hook-exec route cannot change the Codex
/// switch; the trusted CLI, GUI and an undeclared peer can.
#[test]
fn r_016_operations_plugin_switch_set_is_refused_to_narrowed_roles() {
    exercise(switch::OPERATION_SET);
}

/// R-016 item 3, `policy.set_switch` (SRS §13.3 L1740).
#[test]
fn r_016_operations_policy_set_switch_is_refused_to_narrowed_roles() {
    exercise(governor::OPERATION_SET_SWITCH);
}

/// R-016 item 3, `daemon.pause` (SRS §13.3 L1727).
#[test]
fn r_016_operations_daemon_pause_is_refused_to_narrowed_roles() {
    exercise(governor::OPERATION_PAUSE);
}

/// R-016 item 3, `daemon.resume` (SRS §13.3 L1727).
#[test]
fn r_016_operations_daemon_resume_is_refused_to_narrowed_roles() {
    exercise(governor::OPERATION_RESUME);
}

/// A role is declared once per connection and only narrows: a second
/// declaration, even of `cli`, is refused and the adapter role stays; a
/// declaration with another protocol version records nothing, so that
/// peer keeps the protocol-1 behaviour. A narrowed connection's hook-route
/// reads and an unknown job lookup are answered exactly as before.
#[test]
fn r_016_operations_identity_is_declared_once_and_never_widens() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    let socket = &daemon.fixture.socket;
    let set = switch::OPERATION_SET;
    let mut adapter = Peer::declared(socket, &json!({"role": "adapter", "vendor": "codex"}));
    for again in [
        json!({"role": "cli"}),
        json!({"role": "adapter", "vendor": "codex"}),
    ] {
        let response = adapter.call(identity::OPERATION_DECLARE, json!({ "role": again }));
        assert_eq!(
            response.error.map(|error| error.code).as_deref(),
            Some(identity::ERROR_CLIENT_IDENTITY_ALREADY_DECLARED)
        );
    }
    let response = adapter.call(set, json!({"vendor": "codex", "enabled": false}));
    assert_eq!(
        response.error.map(|error| error.code).as_deref(),
        Some(identity::ERROR_UNTRUSTED_ADAPTER)
    );
    let mut plain = Peer::connect(socket);
    let reads = [
        (switch::OPERATION_GET, json!({"vendor": "codex"})),
        (
            governor::OPERATION_GET_SWITCH,
            json!({"key": "governor.enabled"}),
        ),
        (
            jobs::OPERATION_JOB_STATUS,
            json!({"job_id": "00000000000000000000000000000000"}),
        ),
    ];
    for (operation, payload) in reads {
        let narrowed = adapter.call(operation, payload.clone());
        let undeclared = plain.call(operation, payload);
        assert_eq!(
            (narrowed.status, narrowed.result, narrowed.error),
            (undeclared.status, undeclared.result, undeclared.error),
            "{operation}"
        );
    }

    let mut old = Peer::connect(socket);
    let mut request = arc_ipc::Request::new("old-declare", identity::OPERATION_DECLARE);
    request.protocol_version = 2;
    request.payload = json!({"role": {"role": "adapter", "vendor": "codex"}});
    let response = arc_ipc::exchange(&mut old.stream, &request).unwrap();
    assert_eq!(
        response.error.map(|error| error.code).as_deref(),
        Some(arc_ipc::ERROR_PROTOCOL_INCOMPATIBLE)
    );
    let response = old.call(set, json!({"vendor": "codex", "enabled": false}));
    assert!(response.error.is_none(), "{response:?}");
    assert!(!state(socket, set).0);
}
