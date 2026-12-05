//! Lane B (task-2b; POL-012 item 2): `arcctl policy rollback
//! --expected-version N [--json]` over the negotiated `policy.rollback`
//! compare-and-set. It restores the previous learned policy version, never
//! the static L0 policy. A daemon without the operation is reported with
//! `POLICY_ROLLBACK_UNSUPPORTED`; nothing is retried. While
//! `learning.enabled` is OFF the daemon refuses it (`LEARNING_DISABLED`):
//! the reply is printed and the command exits non-zero.
use arc_ipc::learning::rollback::{
    decode_request, decode_result, RollbackResult, LEARNING_DISABLED_MESSAGE,
    OPERATION_POLICY_ROLLBACK, UNSUPPORTED_MESSAGE,
};
use serde_json::json;
use std::path::Path;

pub(super) fn run(socket: &Path, expected_version: u64, json: bool) -> Result<(), String> {
    let payload = json!({ "expected_version": expected_version });
    let request = decode_request(&payload).map_err(str::to_owned)?;
    let value = crate::sweep::exchange(
        socket,
        OPERATION_POLICY_ROLLBACK,
        payload,
        crate::sweep::READ,
    )
    .map_err(|code| {
        if code == arc_ipc::sweep::ERROR_UNSUPPORTED {
            UNSUPPORTED_MESSAGE.to_owned()
        } else {
            code
        }
    })?;
    let reply = decode_result(&value, &request).map_err(|_| crate::IPC_ERROR.to_owned())?;
    if json {
        println!("{}", json!(reply));
    } else {
        println!("{}", text(&reply));
    }
    // A refusal the operator must act on: the reply is printed, then the
    // actionable message goes to stderr with a non-zero exit.
    if matches!(reply, RollbackResult::LearningDisabled { .. }) {
        return Err(LEARNING_DISABLED_MESSAGE.to_owned());
    }
    Ok(())
}

fn text(reply: &RollbackResult) -> String {
    match reply {
        RollbackResult::RolledBack {
            from_version,
            to_version,
            policy_version,
            ..
        } => format!(
            "Policy version {to_version} restored (rolled back from {from_version}; {policy_version})"
        ),
        RollbackResult::Conflict { current_version } => format!(
            "POLICY_ROLLBACK_CONFLICT: the newest learned version is {current_version}; nothing was changed. Read it and try again"
        ),
        RollbackResult::NoPreviousVersion { current_version } => format!(
            "No previous learned version before version {current_version}; nothing was changed"
        ),
        RollbackResult::LearningDisabled { current_version } => format!(
            "Rollback refused: learning.enabled is OFF (newest learned version {current_version}); nothing was changed"
        ),
    }
}
