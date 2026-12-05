//! Registered Phase 3 commands (contract, wave 1): Project Sweep roots
//! (Lane A), one immediate pass, the Activity history, the Docker status
//! (Lane B), the usage-statistics status (Lane C) and the sweep and
//! usage-statistics switches. Each forwards one fixed daemon operation
//! through the bridge; no JS operation name or payload passes through.
use crate::{dto::Received, error::DesktopError, lifecycle::DesktopState};
use arc_ipc::{
    governor::{
        GovernorMutationResult, GovernorSwitchKey, GovernorSwitchReadResult,
        SetGovernorSwitchRequest,
    },
    sweep::{
        docker::DockerStatus,
        project::{RootsRequest, RootsResult},
        telemetry::TelemetryStatus,
        HistoryRequest, HistoryResult, RunRequest, RunResult,
    },
};
use tauri::State;

#[tauri::command]
pub async fn sweep_roots(
    state: State<'_, DesktopState>,
    request: RootsRequest,
) -> Result<Received<RootsResult>, DesktopError> {
    state.bridge.sweep_roots_async(request).await
}

#[tauri::command]
pub async fn sweep_run(
    state: State<'_, DesktopState>,
    request: RunRequest,
) -> Result<Received<RunResult>, DesktopError> {
    state.bridge.sweep_run_async(request).await
}

#[tauri::command]
pub async fn sweep_history(
    state: State<'_, DesktopState>,
    request: HistoryRequest,
) -> Result<Received<HistoryResult>, DesktopError> {
    state.bridge.sweep_history_async(request).await
}

#[tauri::command]
pub async fn sweep_docker_status(
    state: State<'_, DesktopState>,
) -> Result<Received<DockerStatus>, DesktopError> {
    state.bridge.sweep_docker_status_async().await
}

#[tauri::command]
pub async fn telemetry_status(
    state: State<'_, DesktopState>,
) -> Result<Received<TelemetryStatus>, DesktopError> {
    state.bridge.telemetry_status_async().await
}

#[tauri::command]
pub async fn sweep_switch_get(
    state: State<'_, DesktopState>,
    key: GovernorSwitchKey,
) -> Result<Received<GovernorSwitchReadResult>, DesktopError> {
    state.bridge.sweep_switch_get_async(key).await
}

#[tauri::command]
pub async fn sweep_switch_set(
    state: State<'_, DesktopState>,
    request: SetGovernorSwitchRequest,
) -> Result<Received<GovernorMutationResult>, DesktopError> {
    state.bridge.sweep_switch_set_async(request).await
}
