//! Lane C (task-2c; MTR-017): `arcctl meter core-hours --range R
//! [--end-ms <UNIX_MS>] --json` over `meter.jobs_per_core_hour`. Prints the
//! validated typed reply; zero or unknown core-hours is `null`.
use super::trend::Range;
use arc_ipc::meter::core_hours::{decode_result, CoreHoursQuery, OPERATION_JOBS_PER_CORE_HOUR};
use serde_json::json;
use std::path::Path;

const INVALID: &str = "INVALID_REQUEST\nUse arcctl meter core-hours --range hour|day|week|month [--end-ms <UNIX_MS>] --json.";

pub(super) fn run(socket: &Path, range: Range, end_ms: Option<u64>) -> Result<(), String> {
    let end_ms = match end_ms {
        Some(end) => end,
        None => arc_ipc::locality::now_ms().ok_or_else(|| INVALID.to_owned())?,
    };
    let query = CoreHoursQuery {
        range: range.into(),
        end_ms,
    };
    if query.window().is_none() {
        return Err(INVALID.to_owned());
    }
    let value = crate::sweep::exchange(
        socket,
        OPERATION_JOBS_PER_CORE_HOUR,
        json!(query),
        crate::sweep::READ,
    )?;
    let reply = decode_result(&value, &query).map_err(|_| crate::IPC_ERROR.to_owned())?;
    println!("{}", json!(reply));
    Ok(())
}
