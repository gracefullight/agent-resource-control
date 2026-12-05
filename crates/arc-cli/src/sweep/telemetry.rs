//! Lane C: `arcctl sweep telemetry status` rendering. Lane C owns this file
//! from wave 2.
use arc_ipc::sweep::telemetry::TelemetryStatus;

pub(super) fn print(status: &TelemetryStatus) {
    println!(
        "Anonymous usage statistics {}. Endpoint {}. {} queued.",
        if status.enabled { "on" } else { "off" },
        if status.endpoint_configured {
            "configured"
        } else {
            "not configured"
        },
        status.queued_events
    );
}
