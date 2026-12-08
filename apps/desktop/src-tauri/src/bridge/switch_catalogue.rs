//! Switch-catalogue contract (wave 1): the registered desktop routes to
//! `sweep.cleanup_summary` (`notifications.cleanup`, SRS 15.4 L2120) and
//! `meter.measurement` (`meter.enabled`, SRS 15.5 L2126). The catalogue
//! switches themselves are served by `policy_switch_get/set`
//! (`bridge::learning`). Every reply is validated by the shared `arc_ipc`
//! decoder before the WebView sees it.
use super::{DesktopBridge, READ_DEADLINE};
use crate::{dto::Received, error::DesktopError};
use arc_ipc::{
    meter::measurement::{self, MeterMeasurement},
    sweep::cleanup_summary::{self, CleanupSummaries},
};
use serde_json::json;

impl DesktopBridge {
    /// The committed `notifications.cleanup` switch and the stored cleanup
    /// summaries, newest first.
    pub async fn sweep_cleanup_summary_async(
        &self,
    ) -> Result<Received<CleanupSummaries>, DesktopError> {
        self.blocking(move |bridge| {
            bridge.sweep_call(
                cleanup_summary::OPERATION_CLEANUP_SUMMARY,
                json!({}),
                READ_DEADLINE,
                false,
                cleanup_summary::decode_result,
            )
        })
        .await
    }

    /// Whether usage measurement is recording or paused (`meter.enabled`).
    pub async fn meter_measurement_async(
        &self,
    ) -> Result<Received<MeterMeasurement>, DesktopError> {
        self.blocking(move |bridge| {
            bridge.sweep_call(
                measurement::OPERATION_METER_MEASUREMENT,
                json!({}),
                READ_DEADLINE,
                false,
                measurement::decode_result,
            )
        })
        .await
    }
}
