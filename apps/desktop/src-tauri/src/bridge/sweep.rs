//! Phase 3 sweeps and usage statistics (contract, wave 1): the registered
//! desktop route to the daemon's `sweep.*`, `telemetry.status` and the
//! sweep/telemetry keys of `policy.get_switch`/`policy.set_switch`. Every
//! reply is validated by the shared `arc_ipc` decoders before the WebView
//! sees it; the WebView never reaches the daemon or the network itself.
//! Once a mutation was sent, a lost reply is `uncertain`. Every
//! `sweep.roots` request is preceded by `sweep.capabilities`: a daemon that
//! does not advertise exactly `sweep.v1` never receives the roots request.
use super::{DesktopBridge, READ_DEADLINE};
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
    sweep::{
        self as wire,
        docker::DockerStatus,
        project::{RootsRequest, RootsResult},
        telemetry::TelemetryStatus,
        HistoryRequest, HistoryResult, RunRequest, RunResult,
    },
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// A pass may walk roots or call Docker.
const RUN_DEADLINE: Duration = Duration::from_secs(330);

fn invalid() -> DesktopError {
    DesktopError::new(ErrorCode::InvalidRequest)
}
fn invalid_reply() -> DesktopError {
    DesktopError::new(ErrorCode::InvalidReply)
}

impl DesktopBridge {
    pub(super) fn sweep_call<T: Send + 'static>(
        &self,
        operation: &'static str,
        payload: Value,
        deadline: Duration,
        mutation: bool,
        decode: impl FnOnce(&Value) -> Result<T, &'static str>,
    ) -> Result<Received<T>, DesktopError> {
        let value =
            self.session_exchange(operation, payload, Instant::now() + deadline, mutation)?;
        let data = decode(&value).map_err(|_| {
            if mutation {
                DesktopError::new(ErrorCode::Uncertain)
            } else {
                invalid_reply()
            }
        })?;
        self.received(data).map_err(|error| {
            if mutation {
                DesktopError::new(ErrorCode::Uncertain)
            } else {
                error
            }
        })
    }

    /// Negotiate `sweep.v1` with the daemon. Nothing is mutated here, so a
    /// failure is a plain error even when the request that follows is a
    /// mutation: an old daemon answers `unsupported`, a peer whose reply is
    /// not a well-formed advertisement is `invalid_reply`, and one that
    /// advertises anything but `sweep.v1` is `unsupported`.
    fn sweep_negotiate(&self) -> Result<(), DesktopError> {
        let value = self.session_exchange(
            wire::OPERATION_CAPABILITIES,
            Value::Null,
            Instant::now() + READ_DEADLINE,
            false,
        )?;
        let advertised: wire::SweepCapabilities =
            wire::decode(&value, wire::MAX_REQUEST_BYTES).map_err(|_| invalid_reply())?;
        if advertised == wire::SweepCapabilities::supported() {
            Ok(())
        } else {
            Err(DesktopError::new(ErrorCode::Unsupported))
        }
    }

    pub async fn sweep_roots_async(
        &self,
        request: RootsRequest,
    ) -> Result<Received<RootsResult>, DesktopError> {
        if !request.is_valid() {
            return Err(invalid());
        }
        let mutation = request.is_mutation();
        self.blocking(move |bridge| {
            bridge.sweep_negotiate()?;
            bridge.sweep_call(
                wire::OPERATION_ROOTS,
                json!(request),
                READ_DEADLINE,
                mutation,
                wire::project::decode_roots_result,
            )
        })
        .await
    }

    pub async fn sweep_run_async(
        &self,
        request: RunRequest,
    ) -> Result<Received<RunResult>, DesktopError> {
        self.blocking(move |bridge| {
            bridge.sweep_call(
                wire::OPERATION_RUN,
                json!(request),
                RUN_DEADLINE,
                true,
                wire::decode_run_result,
            )
        })
        .await
    }

    pub async fn sweep_history_async(
        &self,
        request: HistoryRequest,
    ) -> Result<Received<HistoryResult>, DesktopError> {
        if !request.is_valid() {
            return Err(invalid());
        }
        self.blocking(move |bridge| {
            let query = request.clone();
            bridge.sweep_call(
                wire::OPERATION_HISTORY,
                json!(request),
                READ_DEADLINE,
                false,
                move |v| wire::decode_history_result(v, &query),
            )
        })
        .await
    }

    pub async fn sweep_docker_status_async(&self) -> Result<Received<DockerStatus>, DesktopError> {
        self.blocking(|bridge| {
            bridge.sweep_call(
                wire::OPERATION_DOCKER_STATUS,
                Value::Null,
                READ_DEADLINE,
                false,
                wire::docker::decode_status,
            )
        })
        .await
    }

    pub async fn telemetry_status_async(&self) -> Result<Received<TelemetryStatus>, DesktopError> {
        self.blocking(|bridge| {
            bridge.sweep_call(
                wire::OPERATION_TELEMETRY_STATUS,
                Value::Null,
                READ_DEADLINE,
                false,
                wire::telemetry::decode_status,
            )
        })
        .await
    }

    /// Read one sweep or usage-statistics switch.
    pub async fn sweep_switch_get_async(
        &self,
        key: GovernorSwitchKey,
    ) -> Result<Received<GovernorSwitchReadResult>, DesktopError> {
        if !key.is_sweep() {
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

    /// Change one sweep or usage-statistics switch. `sweeper.project_roots`
    /// follows the registered roots and is refused here.
    pub async fn sweep_switch_set_async(
        &self,
        request: SetGovernorSwitchRequest,
    ) -> Result<Received<GovernorMutationResult>, DesktopError> {
        if !request.key.is_sweep()
            || request.key == GovernorSwitchKey::SweeperProjectRoots
            || !request.is_valid()
        {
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
}
