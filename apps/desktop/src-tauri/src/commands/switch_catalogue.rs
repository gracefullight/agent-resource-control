//! Registered switch-catalogue commands (contract, wave 1): the stored
//! cleanup summaries and the Meter measurement state. Each forwards one
//! fixed daemon operation through the bridge; no JS operation name or
//! payload passes through.
use crate::{dto::Received, error::DesktopError, lifecycle::DesktopState};
use arc_ipc::{meter::measurement::MeterMeasurement, sweep::cleanup_summary::CleanupSummaries};
use tauri::State;

#[tauri::command]
pub async fn sweep_cleanup_summary(
    state: State<'_, DesktopState>,
) -> Result<Received<CleanupSummaries>, DesktopError> {
    state.bridge.sweep_cleanup_summary_async().await
}

#[tauri::command]
pub async fn meter_measurement(
    state: State<'_, DesktopState>,
) -> Result<Received<MeterMeasurement>, DesktopError> {
    state.bridge.meter_measurement_async().await
}
