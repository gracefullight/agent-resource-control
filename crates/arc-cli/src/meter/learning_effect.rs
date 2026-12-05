//! Lane C (task-2c; POL-013 item 1, MTR-016 item 1): `arcctl meter
//! learning-effect --json` over `meter.learning_effect`. Prints the
//! validated typed reply: the before/after metrics and the savings estimate,
//! which is always labelled `Estimated`.
use arc_ipc::meter::learning_effect::{decode_result, OPERATION_LEARNING_EFFECT};
use serde_json::json;
use std::path::Path;

pub(super) fn run(socket: &Path) -> Result<(), String> {
    let value = crate::sweep::exchange(
        socket,
        OPERATION_LEARNING_EFFECT,
        json!({}),
        crate::sweep::READ,
    )?;
    let reply = decode_result(&value).map_err(|_| crate::IPC_ERROR.to_owned())?;
    println!("{}", json!(reply));
    Ok(())
}
