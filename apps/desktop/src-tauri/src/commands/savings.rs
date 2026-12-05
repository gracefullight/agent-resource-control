use crate::{dto::Received, error::DesktopError, lifecycle::DesktopState};
use tauri::State;

#[tauri::command]
pub async fn meter_savings(
    state: State<'_, DesktopState>,
) -> Result<Received<serde_json::Value>, DesktopError> {
    // The bridge negotiates and validates the latest recorded savings report.
    state.bridge.meter_savings_async().await
}
