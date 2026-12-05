//! Grok Build through its installed hook (ARC's own `arc.json` in
//! `~/.grok/hooks/` and `<p>/.grok/hooks/`, PreToolUse
//! `run_terminal_command`, `hookSpecificOutput.updatedInput`).
use crate::{coordination, vendor_lane_a_common as common, vendor_lane_support::Lane};
use arc_ipc::plugins::VendorId;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn files(lane: &Lane) -> [PathBuf; 2] {
    [
        lane.home().join(".grok/hooks/arc.json"),
        lane.project.join(".grok/hooks/arc.json"),
    ]
}

/// The user's own hook file beside ARC's, in each scope.
fn user_hooks(name: &str) -> Value {
    json!({"hooks": {"PreToolUse": [
        {"matcher": "Bash", "hooks": [{"type": "command", "command": format!("bin/{name}-guard.sh"), "timeout": 10}]},
    ]}})
}

fn entry(value: &Value) -> &Value {
    let entries = value["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "ARC's file holds only ARC's entry");
    assert_eq!(entries[0]["matcher"], "run_terminal_command");
    &entries[0]
}

pub const VENDOR: common::Vendor = common::Vendor {
    id: VendorId::GrokBuild,
    files,
    originals: |lane| {
        vec![
            (
                lane.home().join(".grok/hooks/guard.json"),
                user_hooks("user"),
            ),
            (
                lane.project.join(".grok/hooks/team.json"),
                user_hooks("team"),
            ),
        ]
    },
    installed: |value| {
        entry(value)["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .to_owned()
    },
    // ARC's file has no user original to compare with; the user's own
    // hook files beside it are checked byte for byte instead.
    strip: |value| value,
    event: |cwd: &Path, session, tool_call, command| {
        json!({
            "hookEventName": "pre_tool_use",
            "hook_event_name": "PreToolUse",
            "sessionId": session,
            "cwd": cwd,
            "workspaceRoot": cwd,
            "permissionMode": "default",
            "toolName": "run_terminal_command",
            "toolUseId": tool_call,
            "toolInputTruncated": false,
            "toolInput": {"command": command},
            "timestamp": "2026-11-27T00:00:00Z",
        })
    },
    reply: |reply, event| {
        let specific = reply["hookSpecificOutput"].as_object().unwrap();
        assert_eq!(specific["hookEventName"], "PreToolUse", "{reply}");
        // No decision: the rewrite applies and Grok's prompt is unchanged.
        assert!(reply.get("decision").is_none(), "{reply}");
        assert!(!specific.contains_key("permissionDecision"), "{reply}");
        let mut updated = specific["updatedInput"].clone();
        let managed = updated["command"].as_str().unwrap().to_owned();
        updated["command"] = event["toolInput"]["command"].clone();
        assert_eq!(updated, event["toolInput"], "only the command changes");
        managed
    },
};

#[test]
fn grok_build_vnd_002_vnd_005_at_plg_01_install_health_and_verbatim_undo_restore_both_scopes() {
    let _serial = coordination::serial();
    common::install_round_trip(&VENDOR);
}

#[test]
fn grok_build_vnd_009_at_plg_01_rewrite_waits_runs_once_unchanged_and_a_duplicate_joins_its_job() {
    let _serial = coordination::serial();
    common::rewrite_journey(&VENDOR);
}
