//! Phase 5 (contract, wave 1, frozen): the registered desktop routes to
//! `power.state` (NFR-028), `daemon.capabilities` (ADR-012) and
//! `setup.status` (R-019). Each reply is validated by the shared `arc_ipc`
//! decoder before the WebView sees it. `setup.status` is the daemon's view
//! of the ARC-owned state file (`arc_ipc::setup::read_status`).
use super::{DesktopBridge, READ_DEADLINE};
use crate::{dto::Received, error::DesktopError};
use arc_ipc::{
    power::{self, PowerState},
    resource_control::{self, DaemonCapabilities},
    setup::{self, SetupStatus},
};
use serde_json::json;

impl DesktopBridge {
    /// The daemon's latest power sample.
    pub async fn power_state_async(&self) -> Result<Received<PowerState>, DesktopError> {
        self.blocking(move |bridge| {
            bridge.sweep_call(
                power::OPERATION_POWER_STATE,
                json!({}),
                READ_DEADLINE,
                false,
                power::decode_result,
            )
        })
        .await
    }

    /// The daemon's per-platform resource-control capabilities.
    pub async fn daemon_capabilities_async(
        &self,
    ) -> Result<Received<DaemonCapabilities>, DesktopError> {
        self.blocking(move |bridge| {
            bridge.sweep_call(
                resource_control::OPERATION_CAPABILITIES,
                json!({}),
                READ_DEADLINE,
                false,
                resource_control::decode_result,
            )
        })
        .await
    }

    /// ARC's own install mode, as the daemon reads it.
    pub async fn setup_status_async(&self) -> Result<Received<SetupStatus>, DesktopError> {
        self.blocking(move |bridge| {
            bridge.sweep_call(
                setup::OPERATION_SETUP_STATUS,
                json!({}),
                READ_DEADLINE,
                false,
                setup::decode_result,
            )
        })
        .await
    }
}
