//! Registered Phase 4 traffic-polish command (contract, wave 1): the
//! stored pressure alerts. It forwards one fixed daemon operation through
//! the bridge; no JS operation name or payload passes through.
use crate::{dto::Received, error::DesktopError, lifecycle::DesktopState};
use arc_ipc::meter::pressure_alerts::PressureAlerts;
use tauri::State;

#[tauri::command]
pub async fn meter_pressure_alerts(
    state: State<'_, DesktopState>,
) -> Result<Received<PressureAlerts>, DesktopError> {
    state.bridge.meter_pressure_alerts_async().await
}
