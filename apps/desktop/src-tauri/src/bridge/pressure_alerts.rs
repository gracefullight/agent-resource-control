//! Phase 4 traffic polish (contract, wave 1): the registered desktop route
//! to `meter.pressure_alerts` (`notifications.critical_pressure`, SRS 15.5
//! L2154). The reply is validated by the shared `arc_ipc` decoder before
//! the WebView sees it.
use super::{DesktopBridge, READ_DEADLINE};
use crate::{dto::Received, error::DesktopError};
use arc_ipc::meter::pressure_alerts::{self, PressureAlerts};
use serde_json::json;

impl DesktopBridge {
    /// The committed switch and the stored alerts, newest first.
    pub async fn meter_pressure_alerts_async(
        &self,
    ) -> Result<Received<PressureAlerts>, DesktopError> {
        self.blocking(move |bridge| {
            bridge.sweep_call(
                pressure_alerts::OPERATION_PRESSURE_ALERTS,
                json!({}),
                READ_DEADLINE,
                false,
                pressure_alerts::decode_result,
            )
        })
        .await
    }
}
