//! Phase 4 self-tuning (contract, wave 1): the registered desktop route to
//! `learning.enabled`, `traffic.adaptive` and `traffic.start_rate_control`
//! on the existing `policy.get_switch` / `policy.set_switch` route (SRS 15.7:
//! the committed value only after the daemon's acknowledgement), the
//! `meter.trend` read (MTR-011) and a job's `traffic.decision_history`
//! with its learned evidence (MTR-013); and, for the learning-and-foreground
//! cycle, `meter.jobs_per_core_hour` (MTR-017) and `meter.learning_effect`
//! (POL-013, MTR-016). Every reply is validated by the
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
    meter::{
        core_hours::{self, CoreHoursQuery, JobsPerCoreHour},
        learning_effect::{self, LearningEffect},
        trend::{self, TrendQuery, TrendResult},
    },
    traffic::decision_history::{self as history, DecisionHistory},
};
use serde_json::json;

fn invalid() -> DesktopError {
    DesktopError::new(ErrorCode::InvalidRequest)
}

/// The switches the `policy_switch_*` commands serve: the POLICY keys and,
/// since the Phase 4 traffic-polish contract, `notifications.critical_pressure`;
/// since the Phase 4 closeout contract, `diagnostics.local`; since the
/// switch-catalogue contract, `GovernorSwitchKey::CATALOGUE`.
fn served(key: GovernorSwitchKey) -> bool {
    GovernorSwitchKey::POLICY.contains(&key)
        || GovernorSwitchKey::NOTIFICATIONS.contains(&key)
        || GovernorSwitchKey::DIAGNOSTICS.contains(&key)
        || GovernorSwitchKey::CATALOGUE.contains(&key)
}

impl DesktopBridge {
    /// Read one served switch (`POLICY`, `NOTIFICATIONS`, `DIAGNOSTICS` or `CATALOGUE`).
    pub async fn policy_switch_get_async(
        &self,
        key: GovernorSwitchKey,
    ) -> Result<Received<GovernorSwitchReadResult>, DesktopError> {
        if !served(key) {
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

    /// Change one served switch by compare-and-set.
    pub async fn policy_switch_set_async(
        &self,
        request: SetGovernorSwitchRequest,
    ) -> Result<Received<GovernorMutationResult>, DesktopError> {
        if !served(request.key) || !request.is_valid() {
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

    /// Completed jobs per CPU core-hour over the `meter.trend` window of
    /// `query` (MTR-017); verbatim transport of the daemon's typed read.
    pub async fn meter_jobs_per_core_hour_async(
        &self,
        query: CoreHoursQuery,
    ) -> Result<Received<JobsPerCoreHour>, DesktopError> {
        if query.window().is_none() {
            return Err(invalid());
        }
        self.blocking(move |bridge| {
            bridge.sweep_call(
                core_hours::OPERATION_JOBS_PER_CORE_HOUR,
                json!(query),
                READ_DEADLINE,
                false,
                move |v| core_hours::decode_result(v, &query),
            )
        })
        .await
    }

    /// The before/after metrics and the Estimated savings (POL-013,
    /// MTR-016); verbatim transport of the daemon's typed read.
    pub async fn meter_learning_effect_async(
        &self,
    ) -> Result<Received<LearningEffect>, DesktopError> {
        self.blocking(move |bridge| {
            bridge.sweep_call(
                learning_effect::OPERATION_LEARNING_EFFECT,
                json!({}),
                READ_DEADLINE,
                false,
                learning_effect::decode_result,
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
