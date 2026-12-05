use super::{classify_request, observe};
use crate::connection::workspace_cache;
use arc_ipc::{Classification, Request, Response, STATUS_OK};
use serde_json::json;

async fn capture(
    operation: &str,
    response: &Response,
    calls: &mut Vec<(&'static str, Classification)>,
) {
    observe(operation, Some(response), |operation, classification| {
        calls.push((operation, classification));
        std::future::ready(())
    })
    .await;
}

#[tokio::test]
async fn classification_observer_never_passes_workspace_cache_responses() {
    let key = "deadbeef".repeat(8);
    let entry = json!({
        "version": arc_ipc::workspace_cache::cache_types::ENTRY_VERSION,
        "files": [{"path": "private-dir/package.json", "identity": {
            "dev": 1, "ino": 2, "size": 3, "mtime_ns": 4, "ctime_ns": 5
        }, "sha256": "a".repeat(64)}],
        "memberships": [], "absent": [], "results": []
    })
    .to_string();
    let mut write = Request::new("write", arc_ipc::workspace_cache::OPERATION);
    write.payload = json!({"action": "write", "key": key, "entry": entry});
    assert_eq!(workspace_cache::handle(&write).unwrap().status, STATUS_OK);
    let mut read = Request::new("read", arc_ipc::workspace_cache::OPERATION);
    read.payload = json!({"action": "read", "key": key});
    let cached = workspace_cache::handle(&read).unwrap();
    assert!(cached.result.as_ref().unwrap()["entry"]
        .as_str()
        .unwrap()
        .contains("private-dir/package.json"));

    let mut calls = Vec::new();
    capture(&read.operation, &cached, &mut calls).await;
    // Even a response with a classification-shaped value cannot bypass the
    // operation boundary when it came from a different route.
    let disguised = Response::ok(
        "cache",
        json!({
            "classification": "BUILD", "locality": "HOST_LOCAL",
            "reason": "CARGO_BUILD", "uncertainty": "NONE"
        }),
    );
    capture(&read.operation, &disguised, &mut calls).await;
    assert!(calls.is_empty());
}

#[tokio::test]
async fn classification_observer_passes_only_successful_typed_results() {
    let mut calls = Vec::new();
    for operation in [
        arc_ipc::OPERATION_JOB_CLASSIFY,
        arc_ipc::locality::OPERATION_CLASSIFY,
        arc_ipc::compute_location::OPERATION_CLASSIFY,
    ] {
        let mut request = Request::new("private-request-id", operation);
        request.payload = if operation == arc_ipc::OPERATION_JOB_CLASSIFY {
            json!({"command": "cargo build", "shell_kind": "sh"})
        } else {
            json!({"command": {"kind": "SHELL", "command": "cargo build", "shell_kind": "sh"},
                "context": {"captured_at_ms": 1, "environment": {"DOCKER_HOST": "private-endpoint"}}})
        };
        let response = classify_request(&request, 1).unwrap();
        assert_eq!(response.status, STATUS_OK);
        capture(operation, &response, &mut calls).await;

        request.protocol_version = 99;
        let incompatible = classify_request(&request, 1).unwrap();
        assert_eq!(incompatible.status, arc_ipc::STATUS_ERROR);
        capture(operation, &incompatible, &mut calls).await;
        request.protocol_version = arc_ipc::PROTOCOL_VERSION;
        request.payload = json!({"invalid": "private-command"});
        let rejected = classify_request(&request, 1).unwrap();
        assert_eq!(rejected.status, arc_ipc::STATUS_ERROR);
        capture(operation, &rejected, &mut calls).await;
    }
    assert_eq!(calls.len(), 3);
    for (operation, fields) in &calls {
        assert!(matches!(
            *operation,
            arc_ipc::OPERATION_JOB_CLASSIFY
                | arc_ipc::locality::OPERATION_CLASSIFY
                | arc_ipc::compute_location::OPERATION_CLASSIFY
        ));
        assert_eq!(
            serde_json::to_value(fields).unwrap(),
            json!({
                "classification": "BUILD", "locality": "HOST_LOCAL",
                "reason": "CARGO_BUILD", "uncertainty": "NONE"
            })
        );
    }
    let extra = Response::ok(
        "bad",
        json!({
            "classification": "BUILD", "locality": "HOST_LOCAL", "reason": "CARGO_BUILD",
            "uncertainty": "NONE", "path": "private-dir/package.json"
        }),
    );
    capture(arc_ipc::OPERATION_JOB_CLASSIFY, &extra, &mut calls).await;
    let inconsistent = Response::ok(
        "bad",
        json!({
            "classification": "TEST", "locality": "HOST_LOCAL",
            "reason": "CARGO_BUILD", "uncertainty": "NONE"
        }),
    );
    capture(arc_ipc::OPERATION_JOB_CLASSIFY, &inconsistent, &mut calls).await;
    assert_eq!(calls.len(), 3);
}
