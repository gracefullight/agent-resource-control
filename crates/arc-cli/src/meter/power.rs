//! `arcctl meter power --json` over `power.state` (Phase 5 Lane C; NFR-028,
//! SRS L2452). Prints the validated typed sample the daemon's Meter took on
//! its existing cadence, plus `reasons`: the learning holds it applies
//! (`PowerState::reasons`, the one mapping). A missing battery has no
//! `battery_percent` and an unknown reading is `unsupported`, never `0`.
use arc_ipc::power::{decode_result, OPERATION_POWER_STATE};
use serde_json::json;
use std::path::Path;

const NOT_SUPPORTED: &str = "UNSUPPORTED_CAPABILITY\nThis daemon does not serve power.state. Use matching arcctl and daemon versions.";

pub(super) fn run(socket: &Path) -> Result<(), String> {
    let value =
        crate::sweep::exchange(socket, OPERATION_POWER_STATE, json!({}), crate::sweep::READ)
            .map_err(|code| {
                if code == arc_ipc::sweep::ERROR_UNSUPPORTED {
                    NOT_SUPPORTED.to_owned()
                } else {
                    code
                }
            })?;
    let state = decode_result(&value).map_err(|_| crate::IPC_ERROR.to_owned())?;
    let mut reply = json!(state);
    reply["reasons"] = json!(state.reasons());
    println!("{reply}");
    Ok(())
}
