//! Qwen Code's documented response shape and pass-through cases, and Lane
//! A's post-uninstall prune. The production path (installed hook, built
//! arcctl, real daemon) is `tests/vendor_lane_a/qwen_code.rs`.
use super::super::super::super::{HookContext, VerifiedSurface};
use super::super::super::{InstallError, VendorAdapter};
use super::{lane_a, Adapter, SPEC, TOOL};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

fn context() -> HookContext {
    HookContext {
        executable: std::env::current_exe().ok(),
    }
}

fn event(command: &str) -> Value {
    json!({
        "session_id": "3acb5359-ba96-4012-935e-ec726553d47c",
        "transcript_path": "/tmp/t.jsonl",
        "cwd": "/work/project",
        "hook_event_name": "PreToolUse",
        "timestamp": "2026-11-27T00:00:00Z",
        "permission_mode": "default",
        "tool_name": TOOL,
        "tool_use_id": "toolu_013uZbuwaEGmySEFAiGDX8op",
        "tool_input": {"command": command, "description": "Build", "is_background": false},
    })
}

fn answer(event: &Value) -> Option<Value> {
    Adapter.handle_verified(event, &context(), Some(&VerifiedSurface))
}

#[test]
fn qwen_code_rewrites_a_governed_call_with_allow_and_every_other_field_kept() {
    let event = event("cargo build");
    let response = answer(&event).expect("a governed call is rewritten");
    let specific = &response["hookSpecificOutput"];
    assert_eq!(specific["hookEventName"], "PreToolUse");
    assert_eq!(specific["permissionDecision"], "allow");
    assert!(specific["permissionDecisionReason"].as_str().is_some());
    let mut updated = specific["updatedInput"].clone();
    let managed = updated["command"].as_str().unwrap().to_owned();
    // A copy of the hook compiled without a digest names no event.
    let keyed = managed.contains(" hook-exec --arc-event ");
    assert!(
        keyed || managed.ends_with("' hook-exec -- cargo build"),
        "{managed}"
    );
    assert!(managed.ends_with(" -- cargo build"), "{managed}");
    for raw in ["3acb5359", "toolu_013uZ"] {
        assert!(!managed.contains(raw), "{managed}");
    }
    updated["command"] = json!("cargo build");
    assert_eq!(updated, event["tool_input"]);
    // One event names one key; another tool call another one.
    let again = answer(&event).unwrap();
    assert_eq!(
        again["hookSpecificOutput"]["updatedInput"]["command"],
        json!(managed)
    );
    let mut other = event.clone();
    other["tool_use_id"] = json!("toolu_other");
    let other = answer(&other).unwrap();
    assert_eq!(
        other["hookSpecificOutput"]["updatedInput"]["command"] != json!(managed),
        keyed
    );
}

#[test]
fn qwen_code_wire_response_keeps_the_original_lexemes() {
    let raw = br#"{"hook_event_name":"PreToolUse","tool_input":{"command":"cargo build","n":1.0e3,"big":12345678901234567890}}"#;
    let response = json!({"hookSpecificOutput": {"updatedInput": {"command": "'/a' hook-exec -- cargo build"}}});
    let wire = String::from_utf8(Adapter.wire_response(raw, &response).unwrap()).unwrap();
    assert!(wire.contains(r#""n":1.0e3"#), "{wire}");
    assert!(wire.contains(r#""big":12345678901234567890"#), "{wire}");
    let wire: Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(wire["hookSpecificOutput"]["permissionDecision"], "allow");
    assert_eq!(
        wire["hookSpecificOutput"]["updatedInput"]["command"],
        "'/a' hook-exec -- cargo build"
    );
}

#[test]
fn qwen_code_passes_every_other_event_through() {
    let mut cases = Vec::new();
    cases.push(event("ls -la"));
    let mut other_tool = event("cargo build");
    other_tool["tool_name"] = json!("write_file");
    cases.push(other_tool);
    let mut post = event("cargo build");
    post["hook_event_name"] = json!("PostToolUse");
    cases.push(post);
    let mut relative = event("cargo build");
    relative["cwd"] = json!("project");
    cases.push(relative);
    let mut alias = event("cargo build");
    alias["tool_name"] = json!("Bash");
    cases.push(alias);
    for case in cases {
        assert_eq!(answer(&case), None, "{case}");
    }
    // Without a verified surface or an arcctl the hook fails open.
    assert_eq!(
        Adapter.handle_verified(&event("cargo build"), &context(), None),
        None
    );
    let none = HookContext { executable: None };
    assert_eq!(
        Adapter.handle_verified(&event("cargo build"), &none, Some(&VerifiedSurface)),
        None
    );
}

#[test]
fn qwen_code_documents_both_scopes_and_needs_an_absolute_workspace() {
    let refused = Adapter.settings_path(super::Scope::Workspace, None);
    assert!(matches!(refused, Err(InstallError::Refused(_))));
    let dir = Scratch::new("qwen-scope");
    let path = Adapter
        .settings_path(super::Scope::Workspace, Some(&dir.0))
        .unwrap();
    assert_eq!(path, dir.0.join(".qwen/settings.json"));
    assert_eq!(SPEC.entries_path, ["hooks", "PreToolUse"]);
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let random = arc_core::process_identity::random_job_id().unwrap();
        let path = std::env::temp_dir().join(format!("arc-{name}-{}", &random[..12]));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lane_a_prune_removes_only_an_empty_arc_container() {
    let dir = Scratch::new("lane-a-prune");
    let settings = dir.0.join("hooks.json");
    let skeleton = json!({"PreToolUse": []});
    let user = "{\n  \"arc-hook\": {\n    \"PreToolUse\": []\n  },\n  \"lint\": {\n    \"PostToolUse\": [\n      {\n        \"n\": 1.0e3\n      }\n    ]\n  }\n}\n";
    let kept = "{\n  \"lint\": {\n    \"PostToolUse\": [\n      {\n        \"n\": 1.0e3\n      }\n    ]\n  }\n}\n";
    fs::write(&settings, user).unwrap();
    lane_a::prune(&SPEC, &settings, "arc-hook", &skeleton).unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), kept);
    // A container with anything in it, or a file without one, is kept.
    let busy = "{\n  \"arc-hook\": {\n    \"PreToolUse\": [\n      1\n    ]\n  }\n}\n";
    fs::write(&settings, busy).unwrap();
    lane_a::prune(&SPEC, &settings, "arc-hook", &skeleton).unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), busy);
    fs::write(&settings, kept).unwrap();
    lane_a::prune(&SPEC, &settings, "arc-hook", &skeleton).unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), kept);
    // Only the empty container left: the file goes.
    fs::write(
        &settings,
        "{\n  \"arc-hook\": {\n    \"PreToolUse\": []\n  }\n}\n",
    )
    .unwrap();
    lane_a::prune(&SPEC, &settings, "arc-hook", &skeleton).unwrap();
    assert!(!settings.exists());
    // An absent file is nothing to prune.
    lane_a::prune(&SPEC, &settings, "arc-hook", &skeleton).unwrap();
    let leftovers: Vec<_> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}
