//! Existing connection seam, owned by the lifecycle audit lane at handoff.
use crate::transport_test_support::{request, setup, spawn_handler};
use arc_ipc::{Request, OPERATION_HELLO, STATUS_OK};

#[path = "lifecycle/offline.rs"]
mod offline;
#[path = "lifecycle/product.rs"]
mod product;

#[tokio::test]
async fn seam_lifecycle_hello_over_connection() {
    let (limits, metrics) = setup();
    let (stream, task) = spawn_handler(limits, metrics);
    let hello = request(&stream, &Request::new("hello", OPERATION_HELLO)).await;
    assert_eq!(hello.status, STATUS_OK);
    assert_eq!(hello.result.unwrap()["daemon"], "running");
    drop(stream);
    task.await.unwrap();
}

#[tokio::test]
async fn adapter_dispatch_accepts_only_validated_redacted_observations() {
    use crate::{admission::Requests, connection};
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    let (limits, metrics) = setup();
    let requests = Requests::new(&limits, Arc::clone(&metrics)).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&events);
    let audit: connection::audit_handler::Handler = Arc::new(move |event, _| {
        let capture = Arc::clone(&capture);
        Box::pin(async move {
            capture.lock().unwrap().push((
                event.class.as_str(),
                event.entity_id,
                event.payload_redacted,
            ));
            Ok(())
        })
    });
    let (server, client) = tokio::net::UnixStream::pair().unwrap();
    let task = tokio::spawn(connection::handle_with_audit(
        server,
        limits,
        requests,
        metrics,
        |_| async { panic!("doctor unused") },
        |_, _| async { Err(arc_ipc::ERROR_INVALID_REQUEST) },
        (
            |_, _, _| async { Err(arc_ipc::ERROR_INVALID_REQUEST) },
            None,
            None,
        ),
        None,
        None,
        Some(audit),
    ));
    for (payload, class) in [
        (
            json!({"kind":"detected", "vendor":"claude-code"}),
            "adapter.detected",
        ),
        (
            json!({"kind":"unhealthy", "vendor":"claude-code", "reason":"missing_session_identity"}),
            "adapter.unhealthy",
        ),
        (
            json!({"kind":"session", "vendor":"claude-code", "event":"opened", "session_key":"a".repeat(64)}),
            "session.opened",
        ),
        (
            json!({"kind":"session", "vendor":"claude-code", "event":"closed", "session_key":"a".repeat(64)}),
            "session.closed",
        ),
    ] {
        let mut message =
            Request::new("observation", arc_ipc::audit::OPERATION_ADAPTER_OBSERVATION);
        message.payload = payload;
        assert_eq!(request(&client, &message).await.status, STATUS_OK);
        assert_eq!(events.lock().unwrap().last().unwrap().0, class);
    }
    let mut invalid = Request::new("invalid", arc_ipc::audit::OPERATION_ADAPTER_OBSERVATION);
    invalid.payload = json!({"kind":"session", "vendor":"claude-code", "event":"opened", "session_key":"raw session"});
    assert_ne!(request(&client, &invalid).await.status, STATUS_OK);
    invalid.protocol_version = arc_ipc::PROTOCOL_VERSION + 1;
    assert_ne!(request(&client, &invalid).await.status, STATUS_OK);
    {
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 4);
        assert_eq!(events[2].1.as_deref(), Some("a".repeat(64).as_str()));
        assert_eq!(events[2].2, Some(json!({"vendor":"claude-code"})));
    }
    drop(client);
    task.await.unwrap();
}
