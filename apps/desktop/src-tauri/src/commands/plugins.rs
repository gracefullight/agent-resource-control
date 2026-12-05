use crate::{dto::Received, error::DesktopError, lifecycle::DesktopState};
use arc_ipc::plugins::switch::{PluginSwitchMutation, SetPluginSwitchRequest};
use tauri::State;

#[tauri::command(rename_all = "snake_case")]
pub async fn plugins_list(
    state: State<'_, DesktopState>,
    catalogue_info: Option<bool>,
) -> Result<Received<serde_json::Value>, DesktopError> {
    // The bridge negotiates and validates the daemon's catalogue record;
    // catalogue information only from a daemon advertising it (Lane C).
    state
        .bridge
        .plugins_list_async(catalogue_info == Some(true))
        .await
}

/// The switch-only control of the Plugins view (ADR-004): the one
/// `plugins.switch.v1.set` mutation, through the bridge (Lane A).
#[tauri::command]
pub async fn plugins_switch_set(
    state: State<'_, DesktopState>,
    request: SetPluginSwitchRequest,
) -> Result<Received<PluginSwitchMutation>, DesktopError> {
    state.bridge.plugins_switch_set_async(request).await
}
