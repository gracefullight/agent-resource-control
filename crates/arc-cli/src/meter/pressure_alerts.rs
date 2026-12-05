//! `arcctl meter pressure-alerts --json` over `meter.pressure_alerts`
//! (Phase 4 traffic-polish contract; `notifications.critical_pressure`).
//! Prints the validated typed reply: the committed switch and the stored
//! alerts, newest first.
use arc_ipc::meter::pressure_alerts::{decode_result, OPERATION_PRESSURE_ALERTS};
use serde_json::json;
use std::path::Path;

pub(super) fn run(socket: &Path) -> Result<(), String> {
    let value = crate::sweep::exchange(
        socket,
        OPERATION_PRESSURE_ALERTS,
        json!({}),
        crate::sweep::READ,
    )?;
    let reply = decode_result(&value).map_err(|_| crate::IPC_ERROR.to_owned())?;
    println!("{}", json!(reply));
    Ok(())
}
