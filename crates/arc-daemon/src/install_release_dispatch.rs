//! Phase 5 seam (contract, frozen): routes the three Phase 5 typed reads to
//! their lane-owned handlers, before any other dispatcher sees them.
//!
//! - `power.state` (NFR-028) → [`power::state`] (Lane C, `power/`), given
//!   the resident meter's snapshot reader (the existing sampler cadence).
//! - `daemon.capabilities` (ADR-012) → [`power::capabilities`] (Lane C).
//! - `setup.status` (R-019) → [`setup_status::response`] (Lane A): the
//!   ARC-owned state file read by `arc_ipc::setup::read_status`.
//!
//! An empty payload is required; a protocol-2 request is not handled here.
//! No handler touches the database, a job or a permit.
use crate::{limits::RuntimeLimits, runtime_metrics::RuntimeMetrics};
use arc_ipc::{power as power_wire, resource_control, setup, Request, Response, PROTOCOL_VERSION};
use std::sync::Arc;
use tokio::net::UnixStream;

#[path = "power/mod.rs"]
pub(crate) mod power;
#[path = "setup_status_dispatch.rs"]
pub(crate) mod setup_status;

/// The reply to `request`, or `None` when it is not a Phase 5 read.
pub(crate) fn response(
    request: &Request,
    meter: Option<&arc_meter::SnapshotReader>,
) -> Option<Response> {
    if request.protocol_version != PROTOCOL_VERSION {
        return None;
    }
    let id = &request.request_id;
    let (valid, reply): (_, fn(&str, Option<&arc_meter::SnapshotReader>) -> Response) =
        match request.operation.as_str() {
            power_wire::OPERATION_POWER_STATE => {
                (power_wire::decode_request(&request.payload), power::state)
            }
            resource_control::OPERATION_CAPABILITIES => (
                resource_control::decode_request(&request.payload),
                |id, _| power::capabilities(id),
            ),
            setup::OPERATION_SETUP_STATUS => (setup::decode_request(&request.payload), |id, _| {
                setup_status::response(id)
            }),
            _ => return None,
        };
    Some(match valid {
        Ok(()) => reply(id, meter),
        Err(code) => Response::error(id, code),
    })
}

/// Return true when the operation was handled here.
pub(crate) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    meter: Option<&arc_meter::SnapshotReader>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    match response(request, meter) {
        Some(reply) => {
            super::respond(stream, &reply, limits, metrics, false).await;
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_three_phase5_reads_are_routed_here_and_payloads_are_empty() {
        let request = |operation: &str, payload| {
            let mut request = Request::new("phase5", operation);
            request.payload = payload;
            request
        };
        for operation in [
            power_wire::OPERATION_POWER_STATE,
            resource_control::OPERATION_CAPABILITIES,
            setup::OPERATION_SETUP_STATUS,
        ] {
            assert!(response(&request(operation, json!({})), None).is_some());
            let refused = response(&request(operation, json!({"x": 1})), None).unwrap();
            assert_eq!(
                refused.error.unwrap().code,
                arc_ipc::ERROR_INVALID_REQUEST,
                "{operation}"
            );
            let mut newer = request(operation, json!({}));
            newer.protocol_version = 2;
            assert!(response(&newer, None).is_none());
        }
        assert!(response(&request("daemon.hello", json!({})), None).is_none());
    }
}
