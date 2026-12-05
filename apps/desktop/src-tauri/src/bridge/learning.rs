//! Phase 4 self-tuning (contract, wave 1): the registered desktop route to
//! `learning.enabled`, `traffic.adaptive` and `traffic.start_rate_control`
//! on the existing `policy.get_switch` / `policy.set_switch` route (SRS 15.7:
//! the committed value only after the daemon's acknowledgement), the
//! `meter.trend` read (MTR-011) and a job's `traffic.decision_history`
//! with its learned evidence (MTR-013). Every reply is validated by the
//! shared `arc_ipc` decoders before the WebView sees it; once a mutation was
//! sent, a lost reply is `uncertain`.
use super::{validate_job_id, DesktopBridge, READ_DEADLINE};
use crate::{
    dto::Received,
    error::{DesktopError, ErrorCode},
};
use arc_ipc::{
    governor::{
        decode_mutation_result, decode_switch_read_result, GetGovernorSwitchRequest,
        GovernorMutationResult, GovernorSwitchKey, GovernorSwitchReadResult,
        SetGovernorSwitchRequest, OPERATION_GET_SWITCH, OPERATION_SET_SWITCH,
    },
    meter::trend::{self, TrendQuery, TrendResult},
    traffic::decision_history::{self as history, DecisionHistory},
};
use serde_json::json;

fn invalid() -> DesktopError {
    DesktopError::new(ErrorCode::InvalidRequest)
}

impl DesktopBridge {
    /// Read one `GovernorSwitchKey::POLICY` switch.
    pub async fn policy_switch_get_async(
        &self,
        key: GovernorSwitchKey,
    ) -> Result<Received<GovernorSwitchReadResult>, DesktopError> {
        if !GovernorSwitchKey::POLICY.contains(&key) {
            return Err(invalid());
        }
        let query = GetGovernorSwitchRequest {
            key,
            mutation_id: None,
        };
        self.blocking(move |bridge| {
            let expected = query.clone();
            bridge.sweep_call(
                OPERATION_GET_SWITCH,
                json!(query),
                READ_DEADLINE,
                false,
                move |v| decode_switch_read_result(v, &expected),
            )
        })
        .await
    }

    /// Change one `GovernorSwitchKey::POLICY` switch by compare-and-set.
    pub async fn policy_switch_set_async(
        &self,
        request: SetGovernorSwitchRequest,
    ) -> Result<Received<GovernorMutationResult>, DesktopError> {
        if !GovernorSwitchKey::POLICY.contains(&request.key) || !request.is_valid() {
            return Err(invalid());
        }
        self.blocking(move |bridge| {
            let expected = request.clone();
            bridge.sweep_call(
                OPERATION_SET_SWITCH,
                json!(request),
                READ_DEADLINE,
                true,
                move |v| decode_mutation_result(v, &expected),
            )
        })
        .await
        .map_err(|error| {
            if matches!(error.code, ErrorCode::Busy | ErrorCode::Cancelled) {
                DesktopError::new(ErrorCode::Rejected)
            } else {
                error
            }
        })
    }

    /// The Hour, Day, Week or Month trend ending at `query.end_ms`.
    pub async fn meter_trend_async(
        &self,
        query: TrendQuery,
    ) -> Result<Received<TrendResult>, DesktopError> {
        if !query.is_valid() {
            return Err(invalid());
        }
        self.blocking(move |bridge| {
            bridge.sweep_call(
                trend::OPERATION_METER_TREND,
                json!(query),
                READ_DEADLINE,
                false,
                move |v| trend::decode_result(v, &query),
            )
        })
        .await
    }

    /// Every recorded decision of one job, with raw reasons and evidence.
    pub async fn traffic_decision_history_async(
        &self,
        job_id: String,
    ) -> Result<Received<DecisionHistory>, DesktopError> {
        let id = validate_job_id(&job_id)?;
        self.blocking(move |bridge| {
            let expected = id.clone();
            bridge.sweep_call(
                history::OPERATION_DECISION_HISTORY,
                json!({ "job_id": id }),
                READ_DEADLINE,
                false,
                move |v| history::decode_reply(v, &expected),
            )
        })
        .await
    }
}
