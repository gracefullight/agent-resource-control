//! Existing classification seam, owned by the job audit lane at handoff.
use crate::transport_test_support::{request, setup, spawn_handler};
use arc_ipc::{Request, OPERATION_JOB_CLASSIFY, STATUS_OK};
use serde_json::json;

#[path = "job_security/production.rs"]
mod production;
#[path = "job_security/storage.rs"]
mod storage;

#[tokio::test]
async fn seam_job_classification_over_connection() {
    let (limits, metrics) = setup();
    let (stream, task) = spawn_handler(limits, metrics);
    let mut message = Request::new("classification", OPERATION_JOB_CLASSIFY);
    message.payload = json!({"command":"cargo build", "shell_kind":"sh"});
    let response = request(&stream, &message).await;
    assert_eq!(response.status, STATUS_OK);
    let classification = response.result.unwrap();
    assert_eq!(classification["classification"], "BUILD");
    assert_eq!(classification["reason"], "CARGO_BUILD");
    drop(stream);
    task.await.unwrap();
}

/// Exercises the connection seam with an unavailable audit writer. This is a
/// synthetic peer test, not the real-CLI authorization acceptance evidence.
#[tokio::test]
async fn classification_and_denial_callbacks_preserve_responses_when_audit_is_busy() {
    use crate::{admission::Requests, connection};
    use arc_ipc::jobs::{JobId, ProcessIdentity, StartRequest};
    use std::{
        sync::{Arc, Mutex},
        time::Instant,
    };
    let (limits, metrics) = setup();
    let requests = Requests::new(&limits, Arc::clone(&metrics)).unwrap();
    let (server, client) = tokio::net::UnixStream::pair().unwrap();
    let records = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&records);
    let audit: connection::audit_handler::Handler = Arc::new(move |event, _| {
        captured.lock().unwrap().push(event);
        Box::pin(async { Err(arc_ipc::ERROR_DB_BUSY) })
    });
    let task = tokio::spawn(connection::handle_with_audit(
        server,
        limits,
        requests,
        metrics,
        |_| async { panic!("doctor not called") },
        |_, _| async { panic!("unauthorized mutation reached the worker") },
        (
            |_, _, _: Instant| async { Err(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY) },
            None,
            None,
        ),
        None,
        None,
        Some(audit),
    ));
    let mut classification = Request::new("private-request-id", OPERATION_JOB_CLASSIFY);
    classification.payload = json!({"command":"cargo build", "shell_kind":"sh"});
    let response = request(&client, &classification).await;
    assert_eq!(response.status, STATUS_OK);
    let typed: arc_ipc::Classification = serde_json::from_value(response.result.unwrap()).unwrap();
    let parent = ProcessIdentity::capture(unsafe { libc::getppid() } as u32).unwrap();
    let mut mutation = Request::new("private-request-id", arc_ipc::jobs::OPERATION_JOB_START);
    mutation.payload = json!(StartRequest::Register {
        job_id: JobId::try_from("c".repeat(32)).unwrap(),
        observer: parent,
        classification: typed,
        usage: None,
    });
    let denied = request(&client, &mutation).await;
    assert_eq!(denied.status, arc_ipc::STATUS_ERROR);
    assert_eq!(denied.error.unwrap().code, arc_ipc::ERROR_INVALID_REQUEST);
    drop(client);
    task.await.unwrap();
    let records = records.lock().unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].class, arc_storage::audit::Class::JobClassified);
    assert_eq!(
        records[0].payload_redacted.as_ref().unwrap()["classification"],
        json!(typed)
    );
    assert_eq!(records[1].class, arc_storage::audit::Class::SecurityDenied);
    assert_eq!(
        records[1].payload_redacted.as_ref().unwrap()["operation"],
        "job.start"
    );
    assert!(!records[1]
        .payload_redacted
        .as_ref()
        .unwrap()
        .to_string()
        .contains("private-request-id"));
}

/// A stalled audit must not turn an authorization rejection into the CLI's
/// uncertain-result fallback. The client uses 600 ms per exchange attempt.
#[tokio::test]
async fn stalled_audit_writer_does_not_delay_lifecycle_authorization_denial() {
    use crate::{
        admission::Requests, connection, limits::RuntimeLimits, runtime_metrics::RuntimeMetrics,
    };
    use arc_ipc::jobs::{JobId, ProcessIdentity, StartRequest};
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    let limits = RuntimeLimits::default();
    let metrics = Arc::new(RuntimeMetrics::new(&limits));
    let requests = Requests::new(&limits, Arc::clone(&metrics)).unwrap();
    let (server, client) = tokio::net::UnixStream::pair().unwrap();
    let audit: connection::audit_handler::Handler =
        Arc::new(|_, _| Box::pin(std::future::pending()));
    let task = tokio::spawn(connection::handle_with_audit(
        server,
        limits,
        requests,
        metrics,
        |_| async { panic!("doctor not called") },
        |_, _| async { panic!("unauthorized mutation reached the worker") },
        (
            |_, _, _: Instant| async { Err(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY) },
            None,
            None,
        ),
        None,
        None,
        Some(audit),
    ));
    let observer = ProcessIdentity::capture(unsafe { libc::getppid() } as u32).unwrap();
    let mut mutation = Request::new("denied", arc_ipc::jobs::OPERATION_JOB_START);
    mutation.payload = json!(StartRequest::Register {
        job_id: JobId::try_from("d".repeat(32)).unwrap(),
        observer,
        classification: serde_json::from_value(json!({
            "classification":"BUILD", "locality":"HOST_LOCAL",
            "reason":"CARGO_BUILD", "uncertainty":"NONE"
        }))
        .unwrap(),
        usage: None,
    });
    let response = tokio::time::timeout(Duration::from_millis(400), request(&client, &mutation))
        .await
        .expect("denial exceeded the CLI exchange budget");
    assert_eq!(response.status, arc_ipc::STATUS_ERROR);
    assert_eq!(response.error.unwrap().code, arc_ipc::ERROR_INVALID_REQUEST);
    drop(client);
    task.await.unwrap();
}
