//! Antigravity's documented `toolCall` event, `overwrite` response and
//! pass-through cases. The production path is
//! `tests/vendor_lane_a/antigravity.rs`.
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
        "toolCall": {"name": TOOL, "args": {
            "CommandLine": command, "Cwd": "/workspace/project", "WaitMsBeforeAsync": 5000}},
        "stepIdx": 19,
        "conversationId": "ec33ebf9-0cba-4100-8142-c61503f6c587",
        "workspacePaths": ["/workspace/project"],
        "modelName": "gemini-3.6-flash-medium",
    })
}

fn answer(event: &Value) -> Option<Value> {
    Adapter.handle_verified(event, &context(), Some(&VerifiedSurface))
}

fn command(response: &Value) -> String {
    response["overwrite"]["CommandLine"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn antigravity_allows_and_overwrites_only_the_command_line() {
    let event = event("cargo build");
    let response = answer(&event).expect("a governed call is rewritten");
    assert_eq!(response["decision"], "allow");
    let overwrite = response["overwrite"].as_object().unwrap();
    assert_eq!(overwrite.len(), 1, "a shallow merge keeps every other arg");
    let managed = command(&response);
    let keyed = managed.contains(" hook-exec --arc-event ");
    assert!(
        keyed || managed.ends_with("' hook-exec -- cargo build"),
        "{managed}"
    );
    assert!(!managed.contains("ec33ebf9"), "{managed}");
    assert_eq!(
        Adapter.session_id(&event),
        Some("ec33ebf9-0cba-4100-8142-c61503f6c587")
    );
    // A redelivery repeats the key; another step, or another call of the
    // same step, names another event.
    assert_eq!(command(&answer(&event).unwrap()), managed);
    let mut step = event.clone();
    step["stepIdx"] = json!(20);
    assert_eq!(command(&answer(&step).unwrap()) != managed, keyed);
    let mut sibling = event.clone();
    sibling["toolCall"]["args"]["Cwd"] = json!("/workspace/other");
    assert_eq!(command(&answer(&sibling).unwrap()) != managed, keyed);
    let wire: Value =
        serde_json::from_slice(&Adapter.wire_response(b"{}", &response).unwrap()).unwrap();
    assert_eq!(wire, response);
}

#[test]
fn antigravity_passes_every_other_event_through() {
    let mut cases = vec![event("npm test")];
    let mut post = event("cargo build");
    post["error"] = json!("");
    cases.push(post);
    let mut other = event("cargo build");
    other["toolCall"]["name"] = json!("view_file");
    cases.push(other);
    let mut relative = event("cargo build");
    relative["toolCall"]["args"]["Cwd"] = json!("project");
    cases.push(relative);
    let mut no_cwd = event("cargo build");
    no_cwd["toolCall"]["args"]
        .as_object_mut()
        .unwrap()
        .remove("Cwd");
    cases.push(no_cwd);
    for case in cases {
        assert_eq!(answer(&case), None, "{case}");
    }
    // Without a step index the call still runs managed, with no event key.
    let mut unkeyed = event("cargo build");
    unkeyed.as_object_mut().unwrap().remove("stepIdx");
    let managed = command(&answer(&unkeyed).unwrap());
    assert!(managed.ends_with("' hook-exec -- cargo build"), "{managed}");
}

#[test]
fn antigravity_probe_event_is_a_governed_run_command_call() {
    let cwd = std::path::Path::new("/tmp/arc-health-probe");
    let probe = Adapter
        .probe_event(cwd, "session", "0123456789abcdef0123456789abcdef")
        .unwrap();
    assert_eq!(probe["toolCall"]["args"]["CommandLine"], "cargo build");
    assert!(answer(&probe).is_some());
}
