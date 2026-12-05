//! Lane A: `plugins.switch.v1` (VND-014, VND-007; ADR-004).
//!
//! The switch operations are routed here, before any other dispatcher that
//! could claim them. The handler is the existing owner-authenticated
//! database worker; the switch rows live in `policy_states`
//! (`arc_storage::plugin_switch`). `get` is the bounded read-only request
//! the installed hook makes; `set` is the only mutation. [`enabled_field`]
//! is the catalogue's `VendorRecord.enabled`, read before assembly: the
//! committed switch for the three vendors ARC installs into, `unavailable`
//! for the others and whenever the read fails, never a guessed value.
use super::policy_dispatch::{self, Handler};
use crate::{limits::RuntimeLimits, runtime_metrics::RuntimeMetrics};
use arc_ipc::{
    plugins::{switch as wire, Observation, VendorId},
    Request, Response, PROTOCOL_VERSION,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::net::UnixStream;

/// One catalogue read of one vendor's switch never takes longer than this.
const FIELD_READ: Duration = Duration::from_secs(2);

pub(crate) enum Input {
    Get(wire::GetPluginSwitchRequest),
    Set(wire::SetPluginSwitchRequest),
}

/// The advertisement locks this daemon holds for the switch.
pub(crate) fn advertisement() -> &'static [&'static str] {
    &[wire::ADVERTISEMENT]
}

/// One vendor's `enabled` catalogue field, read within `deadline`.
pub(crate) async fn enabled_field(
    handler: Option<&Handler>,
    vendor: VendorId,
    deadline: Instant,
) -> Observation<bool> {
    let unobserved = super::plugins_dispatch::assembly::downgrade::unobserved;
    let Some(handler) = handler.filter(|_| wire::is_switchable(vendor)) else {
        return unobserved();
    };
    let query = wire::GetPluginSwitchRequest { vendor };
    let end = deadline.min(Instant::now() + FIELD_READ);
    // A read carries no peer authority; the handler ignores the peer.
    let read = handler(
        policy_dispatch::Input::PluginSwitch(Input::Get(query.clone())),
        0,
        end,
    );
    match tokio::time::timeout_at(tokio::time::Instant::from_std(end), read).await {
        Ok(Ok(policy_dispatch::Value::Read(value))) => match wire::decode_state(&value, &query) {
            Ok(state) => Observation::Observed {
                value: state.enabled,
            },
            Err(_) => unobserved(),
        },
        _ => unobserved(),
    }
}

/// Return true when the operation was a switch operation and was answered.
pub(crate) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    handler: Option<&Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    if request.protocol_version != PROTOCOL_VERSION
        || !matches!(
            request.operation.as_str(),
            wire::OPERATION_GET | wire::OPERATION_SET
        )
    {
        return false;
    }
    let end = Instant::now() + limits.db_response_timeout;
    let send = |response: Response| async move {
        policy_dispatch::write(stream, &response, end, metrics).await
    };
    let Some(handler) = handler else {
        send(Response::error(
            &request.request_id,
            arc_ipc::ERROR_UNSUPPORTED_CAPABILITY,
        ))
        .await;
        return true;
    };
    let mutation = request.operation == wire::OPERATION_SET;
    let input = if mutation {
        wire::decode_set(&request.payload).map(Input::Set)
    } else {
        wire::decode_get(&request.payload).map(Input::Get)
    };
    // Reserve response time within the same absolute budget.
    let work_end = end
        - limits
            .write_timeout
            .min(end.saturating_duration_since(Instant::now()) / 2);
    let result = match (input, crate::platform::peer_pid(stream)) {
        (Err(code), _) => Err(code),
        (_, Err(_)) => Err(arc_ipc::ERROR_INVALID_REQUEST),
        (Ok(input), Ok(peer)) => tokio::time::timeout_at(
            tokio::time::Instant::from_std(work_end),
            handler(policy_dispatch::Input::PluginSwitch(input), peer, work_end),
        )
        .await
        .unwrap_or(Err(arc_ipc::ERROR_DB_BUSY)),
    };
    let response = match result {
        Ok(policy_dispatch::Value::Read(value)) => Response::ok(&request.request_id, value),
        Ok(_) => Response::error(&request.request_id, wire::ERROR_UNAVAILABLE),
        Err(code) if code == arc_ipc::ERROR_DB_BUSY => Response::error(
            &request.request_id,
            if mutation {
                wire::ERROR_WRITE_UNCERTAIN
            } else {
                wire::ERROR_UNAVAILABLE
            },
        ),
        Err(code) => Response::error(&request.request_id, code),
    };
    send(response).await;
    true
}
