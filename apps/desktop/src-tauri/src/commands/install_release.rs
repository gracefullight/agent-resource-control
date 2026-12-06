//! Registered Phase 5 commands (contract, wave 1, frozen): the host power
//! state (NFR-028), the daemon's resource-control capabilities (ADR-012)
//! and ARC's own setup status (R-019). Each forwards one fixed daemon
//! operation through the bridge; no JS operation name or payload passes
//! through.
use crate::{dto::Received, error::DesktopError, lifecycle::DesktopState};
use arc_ipc::{power::PowerState, resource_control::DaemonCapabilities, setup::SetupStatus};
use tauri::State;

#[tauri::command]
pub async fn power_state(
    state: State<'_, DesktopState>,
) -> Result<Received<PowerState>, DesktopError> {
    state.bridge.power_state_async().await
}

#[tauri::command]
pub async fn daemon_capabilities(
    state: State<'_, DesktopState>,
) -> Result<Received<DaemonCapabilities>, DesktopError> {
    state.bridge.daemon_capabilities_async().await
}

#[tauri::command]
pub async fn setup_status(
    state: State<'_, DesktopState>,
) -> Result<Received<SetupStatus>, DesktopError> {
    state.bridge.setup_status_async().await
}
