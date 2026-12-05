//! Keeps the static L0 class windows for claim-semantics tests that run many
//! clean serial jobs on one daemon. Phase 4 Adaptive Execution Windows default
//! ON and would otherwise grow the one-slot Test window those tests assert on,
//! so the switch is turned off through the production `arcctl switch` route.
use super::{output, Daemon, Value};

pub(super) fn adaptive_off(daemon: &Daemon) {
    let mut command = daemon.cli();
    command.args(["switch", "set", "traffic.adaptive", "off", "--json"]);
    let reply = output(command);
    assert!(reply.status.success(), "{reply:?}");
    let reply: Value = serde_json::from_slice(&reply.stdout).unwrap();
    assert_eq!(reply["status"], "COMMITTED", "{reply}");
    assert_eq!(reply["switch"]["enabled"], false, "{reply}");
}

pub(super) fn assert_unchanged(daemon: &Daemon) {
    let changes = daemon.rows(
        "SELECT job_id FROM policy_decisions WHERE reason_code IN ('window_grown','window_shrunk')",
    );
    assert!(
        changes.is_empty(),
        "traffic.adaptive OFF keeps the static windows: {changes:?}"
    );
}
