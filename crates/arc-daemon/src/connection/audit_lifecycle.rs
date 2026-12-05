//! Validated adapter observations, written by the daemon's bounded writer.
use crate::{limits::RuntimeLimits, runtime_metrics::RuntimeMetrics};
use arc_ipc::{
    audit::{self, AdapterObservation, SessionEvent},
    Request, Response, PROTOCOL_VERSION,
};
use arc_storage::audit::{Class, Event, Severity};
use std::{sync::Arc, time::Instant};
use tokio::net::UnixStream;

pub(super) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    audit: Option<&super::audit_handler::Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    if request.protocol_version != PROTOCOL_VERSION
        || request.operation != audit::OPERATION_ADAPTER_OBSERVATION
    {
        return false;
    }
    let deadline = Instant::now() + limits.db_response_timeout;
    let result = match (audit, audit::decode(&request.payload)) {
        (None, _) => Err(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY),
        (_, Err(code)) => Err(code),
        (Some(write), Ok(observation)) => match arc_ipc::locality::now_ms() {
            Some(now) => {
                let event = event(observation, now);
                tokio::time::timeout_at(
                    tokio::time::Instant::from_std(deadline),
                    write(event, deadline),
                )
                .await
                .unwrap_or(Err(arc_ipc::ERROR_DB_BUSY))
            }
            None => Err(arc_ipc::ERROR_DB_BUSY),
        },
    };
    let response = match result {
        Ok(()) => Response::ok(&request.request_id, serde_json::json!({})),
        Err(code) => Response::error(&request.request_id, code),
    };
    super::respond(stream, &response, limits, metrics, false).await;
    true
}

fn event(observation: AdapterObservation, created_at_ms: u64) -> Event {
    let (class, severity, entity_id, payload_redacted) = match observation {
        AdapterObservation::Detected { vendor } => (
            Class::AdapterDetected,
            Severity::Info,
            None,
            serde_json::json!({"vendor": vendor}),
        ),
        AdapterObservation::Unhealthy { vendor, reason } => (
            Class::AdapterUnhealthy,
            Severity::Warn,
            None,
            serde_json::json!({"vendor": vendor, "reason": reason}),
        ),
        AdapterObservation::Session {
            vendor,
            event,
            session_key,
        } => (
            match event {
                SessionEvent::Opened => Class::SessionOpened,
                SessionEvent::Closed => Class::SessionClosed,
            },
            Severity::Debug,
            Some(session_key.as_str().to_owned()),
            serde_json::json!({"vendor": vendor}),
        ),
    };
    Event {
        class,
        severity,
        entity_id,
        payload_redacted: Some(payload_redacted),
        created_at_ms,
    }
}
