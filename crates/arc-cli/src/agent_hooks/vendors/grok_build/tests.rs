//! Grok Build's documented camelCase event, response shape and pass-through
//! cases. The production path is `tests/vendor_lane_a/grok_build.rs`.
use super::super::super::super::{HookContext, VerifiedSurface};
use super::super::super::VendorAdapter;
use super::{Adapter, TOOL};
use serde_json::{json, Value};

fn context() -> HookContext {
    HookContext {
        executable: std::env::current_exe().ok(),
    }
}

fn event(command: &str) -> Value {
    json!({
        "hookEventName": "pre_tool_use",
        "hook_event_name": "PreToolUse",
        "sessionId": "abc-123-session",
        "cwd": "/work/project",
        "workspaceRoot": "/work/project",
        "permissionMode": "default",
        "toolName": TOOL,
        "toolUseId": "call_7Q2",
        "toolInputTruncated": false,
        "toolInput": {"command": command},
        "timestamp": "2026-04-14T12:00:00Z",
    })
}

fn answer(event: &Value) -> Option<Value> {
    Adapter.handle_verified(event, &context(), Some(&VerifiedSurface))
}

#[test]
fn grok_build_rewrites_through_updated_input_without_a_decision() {
    let event = event("cargo build");
    let response = answer(&event).expect("a governed call is rewritten");
    let specific = response["hookSpecificOutput"].as_object().unwrap();
    assert_eq!(specific["hookEventName"], "PreToolUse");
    // No decision: the rewrite applies and the permission flow is Grok's.
    assert!(response.get("decision").is_none());
    assert!(!specific.contains_key("permissionDecision"));
    let managed = specific["updatedInput"]["command"].as_str().unwrap();
    let keyed = managed.contains(" hook-exec --arc-event ");
    assert!(
        keyed || managed.ends_with("' hook-exec -- cargo build"),
        "{managed}"
    );
    for raw in ["abc-123", "call_7Q2"] {
        assert!(!managed.contains(raw), "{managed}");
    }
    // The session digest reads Grok's own field.
    assert_eq!(Adapter.session_id(&event), Some("abc-123-session"));
    // The same ids under Qwen Code's domain give another key.
    let qwen = super::super::qwen_code::Adapter.handle_verified(
        &json!({
            "session_id": "abc-123-session", "tool_use_id": "call_7Q2",
            "cwd": "/work/project", "hook_event_name": "PreToolUse",
            "tool_name": "run_shell_command", "tool_input": {"command": "cargo build"},
        }),
        &context(),
        Some(&VerifiedSurface),
    );
    let qwen = qwen.unwrap()["hookSpecificOutput"]["updatedInput"]["command"].clone();
    assert_eq!(qwen != json!(managed), keyed);
}

#[test]
fn grok_build_wire_response_restores_the_whole_tool_input() {
    let raw = br#"{"hook_event_name":"PreToolUse","toolInput":{"command":"cargo build","timeout_ms":1.5e4}}"#;
    let response = json!({"hookSpecificOutput": {"updatedInput": {"command": "'/a' hook-exec -- cargo build"}}});
    let wire = String::from_utf8(Adapter.wire_response(raw, &response).unwrap()).unwrap();
    assert!(wire.contains(r#""timeout_ms":1.5e4"#), "{wire}");
    let wire: Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(
        wire,
        json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "updatedInput": {
            "command": "'/a' hook-exec -- cargo build", "timeout_ms": 1.5e4}}})
    );
}

#[test]
fn grok_build_passes_every_other_event_through() {
    let mut cases = vec![event("ls")];
    let mut truncated = event("cargo build");
    truncated["toolInputTruncated"] = json!(true);
    cases.push(truncated);
    let mut snake = event("cargo build");
    snake["tool_name"] = snake["toolName"].take();
    cases.push(snake);
    let mut other = event("cargo build");
    other["toolName"] = json!("read_file");
    cases.push(other);
    let mut post = event("cargo build");
    post["hook_event_name"] = json!("PostToolUse");
    cases.push(post);
    let mut relative = event("cargo build");
    relative["cwd"] = json!("project");
    cases.push(relative);
    for case in cases {
        assert_eq!(answer(&case), None, "{case}");
    }
}
