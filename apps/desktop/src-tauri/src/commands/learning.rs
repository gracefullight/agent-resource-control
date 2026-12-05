//! Registered Phase 4 commands (contract, wave 1): the Traffic and learning
//! switches, the Meter trend and a job's decision history. Each forwards one
//! fixed daemon operation through the bridge; no JS operation name or
//! payload passes through.
use crate::{dto::Received, error::DesktopError, lifecycle::DesktopState};
use arc_ipc::{
    governor::{
        GovernorMutationResult, GovernorSwitchKey, GovernorSwitchReadResult,
        SetGovernorSwitchRequest,
    },
    meter::trend::{TrendQuery, TrendResult},
    traffic::decision_history::DecisionHistory,
};
use tauri::State;

#[tauri::command]
pub async fn policy_switch_get(
    state: State<'_, DesktopState>,
    key: GovernorSwitchKey,
) -> Result<Received<GovernorSwitchReadResult>, DesktopError> {
    state.bridge.policy_switch_get_async(key).await
}

#[tauri::command]
pub async fn policy_switch_set(
    state: State<'_, DesktopState>,
    request: SetGovernorSwitchRequest,
) -> Result<Received<GovernorMutationResult>, DesktopError> {
    state.bridge.policy_switch_set_async(request).await
}

#[tauri::command]
pub async fn meter_trend(
    state: State<'_, DesktopState>,
    query: TrendQuery,
) -> Result<Received<TrendResult>, DesktopError> {
    state.bridge.meter_trend_async(query).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn traffic_decision_history(
    state: State<'_, DesktopState>,
    job_id: String,
) -> Result<Received<DecisionHistory>, DesktopError> {
    state.bridge.traffic_decision_history_async(job_id).await
}
