use crate::{dto::Received, error::DesktopError, lifecycle::DesktopState};
use tauri::State;

#[tauri::command]
pub async fn meter_vendor_resources(
    state: State<'_, DesktopState>,
) -> Result<Received<serde_json::Value>, DesktopError> {
    // The bridge negotiates and projects the vendor usage summary.
    state.bridge.meter_vendor_resources_async().await
}
