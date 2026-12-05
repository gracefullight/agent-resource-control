//! Job lane owns these classification and authorization observation hooks.
use arc_ipc::Classification;
use arc_storage::audit::{Class, Event, Severity};
use std::time::{Duration, Instant};

pub(super) async fn classified(
    audit: Option<&super::audit_handler::Handler>,
    operation: &'static str,
    classification: Classification,
    deadline: Instant,
) {
    let Some(audit) = audit else { return };
    let Some(created_at_ms) = arc_ipc::locality::now_ms() else {
        return;
    };
    let event = Event {
        class: Class::JobClassified,
        severity: Severity::Info,
        entity_id: None,
        payload_redacted: Some(serde_json::json!({
            "operation": operation,
            "classification": classification,
        })),
        created_at_ms,
    };
    let _ = tokio::time::timeout_at(
        tokio::time::Instant::from_std(deadline),
        audit(event, deadline),
    )
    .await;
}

pub(super) async fn denied(
    audit: Option<&super::audit_handler::Handler>,
    operation: &str,
    peer_pid: Option<u32>,
    deadline: Instant,
) {
    let Some(audit) = audit else { return };
    let Some(created_at_ms) = arc_ipc::locality::now_ms() else {
        return;
    };
    // This callback is reached only after lifecycle decoding and authorization.
    // Whitelist operation names so arbitrary request text is never persisted.
    let operation = match operation {
        arc_ipc::jobs::OPERATION_JOB_START => "job.start",
        arc_ipc::jobs::OPERATION_JOB_START_LOCALITY => "job.start.locality.v1",
        arc_ipc::jobs::OPERATION_JOB_COMPLETE => "job.complete",
        arc_ipc::request::OPERATION => "job.request.v1",
        _ => "lifecycle.other",
    };
    let event = Event {
        class: Class::SecurityDenied,
        severity: Severity::Warn,
        entity_id: None,
        payload_redacted: Some(serde_json::json!({"operation": operation, "peer_pid": peer_pid})),
        created_at_ms,
    };
    // A rejected mutation must reach the client before its 600 ms exchange
    // attempt expires, even if the independent audit writer is stalled.
    let audit_deadline = deadline.min(Instant::now() + Duration::from_millis(100));
    let _ = tokio::time::timeout_at(
        tokio::time::Instant::from_std(audit_deadline),
        audit(event, audit_deadline),
    )
    .await;
}
