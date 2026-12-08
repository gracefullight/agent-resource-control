//! `arcctl meter measurement --json` over `meter.measurement`
//! (switch-catalogue contract; `meter.enabled`, SRS 15.5 L2126): whether
//! usage measurement is recording or paused, and since when. While paused,
//! the human `arcctl meter trend` names the pause first, so a stretch with
//! no rollup is never read as zero usage (SRS 15.8).
use arc_ipc::meter::measurement::{decode_result, MeterMeasurement, OPERATION_METER_MEASUREMENT};
use serde_json::json;
use std::path::Path;

fn read(socket: &Path) -> Result<MeterMeasurement, String> {
    let value = crate::sweep::exchange(
        socket,
        OPERATION_METER_MEASUREMENT,
        json!({}),
        crate::sweep::READ,
    )?;
    decode_result(&value).map_err(|_| crate::IPC_ERROR.to_owned())
}

pub(super) fn run(socket: &Path) -> Result<(), String> {
    println!("{}", json!(read(socket)?));
    Ok(())
}

/// The human pause line, when measurement is paused (nothing otherwise, or
/// when the daemon does not serve the read).
pub(super) fn paused_line(socket: &Path) -> Option<String> {
    read(socket).ok().and_then(|reply| text(&reply))
}

fn text(reply: &MeterMeasurement) -> Option<String> {
    if reply.enabled {
        return None;
    }
    let since = reply
        .paused_since_ms
        .map_or_else(String::new, |ms| format!(" since {ms} (Unix ms)"));
    Some(format!(
        "Measurement paused{since}. Earlier data is kept; no new usage is recorded until Measure Agent Usage is on.\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_paused_measurement_has_a_line_and_it_names_the_time() {
        assert_eq!(text(&MeterMeasurement::of_switch(true, Some(5))), None);
        assert_eq!(
            text(&MeterMeasurement::of_switch(false, Some(5))).unwrap(),
            "Measurement paused since 5 (Unix ms). Earlier data is kept; no new usage is recorded until Measure Agent Usage is on.\n"
        );
    }
}
