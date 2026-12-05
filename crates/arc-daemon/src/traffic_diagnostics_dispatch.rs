//! Negotiated read on the same authenticated connection and bounded writer.
use super::{write, Handler, Input, Value};
use crate::{limits::RuntimeLimits, runtime_metrics::RuntimeMetrics};
use arc_ipc::{traffic::diagnostics as wire, Request, Response, PROTOCOL_VERSION};
use std::{sync::Arc, time::Instant};
use tokio::net::UnixStream;

pub(super) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    handler: Option<&Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    if request.protocol_version != PROTOCOL_VERSION
        || !matches!(
            request.operation.as_str(),
            wire::OPERATION_CAPABILITIES
                | wire::OPERATION_JOB
                | wire::OPERATION_PYTHON_CAPABILITIES
                | wire::OPERATION_PYTHON_JOB
                | arc_ipc::traffic::native::OPERATION_DIAGNOSTICS_CAPABILITIES
                | arc_ipc::traffic::native::OPERATION_DIAGNOSTICS_JOB
                | arc_ipc::traffic::catalogue::OPERATION_DIAGNOSTICS_CAPABILITIES
                | arc_ipc::traffic::catalogue::OPERATION_DIAGNOSTICS_JOB
                | arc_ipc::traffic::long_lease::OPERATION_DIAGNOSTICS_JOB
        )
    {
        return false;
    }
    let deadline = Instant::now() + limits.db_response_timeout;
    let send =
        |response: Response| async move { write(stream, &response, deadline, metrics).await };
    // An unavailable handler rejects the operation before any new vocabulary.
    let Some(handler) = handler else {
        send(Response::error(
            &request.request_id,
            arc_ipc::ERROR_UNSUPPORTED_CAPABILITY,
        ))
        .await;
        return true;
    };
    if matches!(
        request.operation.as_str(),
        wire::OPERATION_CAPABILITIES
            | wire::OPERATION_PYTHON_CAPABILITIES
            | arc_ipc::traffic::native::OPERATION_DIAGNOSTICS_CAPABILITIES
            | arc_ipc::traffic::catalogue::OPERATION_DIAGNOSTICS_CAPABILITIES
    ) {
        send(
            if arc_ipc::traffic::decode_probe(&request.payload).is_ok() {
                Response::ok(
                    &request.request_id,
                    serde_json::json!({"capability": match request.operation.as_str() {
                        arc_ipc::traffic::native::OPERATION_DIAGNOSTICS_CAPABILITIES => arc_ipc::traffic::native::DIAGNOSTICS_CAPABILITY,
                        arc_ipc::traffic::catalogue::OPERATION_DIAGNOSTICS_CAPABILITIES => arc_ipc::traffic::catalogue::DIAGNOSTICS_CAPABILITY,
                        wire::OPERATION_PYTHON_CAPABILITIES => wire::PYTHON_CAPABILITY,
                        _ => wire::CAPABILITY,
                    }}),
                )
            } else {
                Response::error(&request.request_id, arc_ipc::ERROR_INVALID_REQUEST)
            },
        )
        .await;
        return true;
    }
    let work_end = deadline
        - limits
            .write_timeout
            .min(deadline.saturating_duration_since(Instant::now()) / 2);
    let query = wire::decode_request(&request.payload);
    let result = match (query.as_ref(), crate::platform::peer_pid(stream)) {
        (Err(code), _) => Err(*code),
        (_, Err(_)) => Err(arc_ipc::ERROR_INVALID_REQUEST),
        (Ok(query), Ok(peer)) => tokio::time::timeout_at(
            tokio::time::Instant::from_std(work_end),
            handler(Input::Diagnostics(query.job_id.clone()), peer, work_end),
        )
        .await
        .unwrap_or(Err(arc_ipc::ERROR_DB_BUSY)),
    };
    let response = match result {
        Ok(Value::Diagnostics(value)) => {
            // Validate stored facts before a compatibility projection could
            // conceal an inconsistent classification or malformed admission.
            let expected = query.expect("validated query").job_id;
            if value.is_valid() && value.job_id == expected {
                // Only the long-lease read returns a DEV_SERVER or WATCH record.
                let value = if request.operation
                    == arc_ipc::traffic::long_lease::OPERATION_DIAGNOSTICS_JOB
                {
                    value
                } else {
                    Box::new(arc_ipc::traffic::long_lease::project_diagnostic(*value))
                };
                let value = if request.operation == wire::OPERATION_JOB {
                    value.legacy()
                } else if request.operation == wire::OPERATION_PYTHON_JOB {
                    value.before_native()
                } else if request.operation == arc_ipc::traffic::native::OPERATION_DIAGNOSTICS_JOB {
                    // Native v1 readers, including the desktop, predate v2.
                    value.before_catalogue()
                } else {
                    *value
                };
                let payload = serde_json::json!(value);
                if wire::decode_result(&payload, &expected).is_ok() {
                    Response::ok(&request.request_id, payload)
                } else {
                    Response::error(&request.request_id, arc_ipc::ERROR_DB_BUSY)
                }
            } else {
                Response::error(&request.request_id, arc_ipc::ERROR_DB_BUSY)
            }
        }
        Err(code) => Response::error(&request.request_id, code),
        _ => Response::error(&request.request_id, arc_ipc::ERROR_DB_BUSY),
    };
    send(response).await;
    true
}
