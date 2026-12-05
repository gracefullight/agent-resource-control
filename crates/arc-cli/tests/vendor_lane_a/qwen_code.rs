//! Qwen Code through its installed hook (`~/.qwen/settings.json` and
//! `<p>/.qwen/settings.json`, PreToolUse `run_shell_command`,
//! `hookSpecificOutput.updatedInput`).
use crate::{coordination, vendor_lane_a_common as common};
use arc_ipc::plugins::VendorId;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MARKER: &str = "# ARC Qwen Code hook id=";

/// Settings in the installers' canonical form with the user's own hooks.
fn settings(name: &str) -> Value {
    json!({
        "general": {"vimMode": true},
        "hooks": {
            "PostToolUse": [{"matcher": "write_file", "hooks": [{"type": "command", "command": "echo after"}]}],
            "PreToolUse": [
                {"matcher": "^run_shell_command$", "hooks": [{"type": "command", "command": format!("echo {name}-first"), "timeout": 5}]},
                {"matcher": "write_file", "hooks": [{"type": "command", "command": "echo second"}]},
            ],
        },
        "model": {"name": "qwen3-coder-plus"},
    })
}

fn files(lane: &crate::vendor_lane_support::Lane) -> [PathBuf; 2] {
    [
        lane.home().join(".qwen/settings.json"),
        lane.project.join(".qwen/settings.json"),
    ]
}

fn arc_index(value: &Value) -> usize {
    let entries = value["hooks"]["PreToolUse"].as_array().unwrap();
    let index = entries
        .iter()
        .position(|entry| entry.to_string().contains(MARKER))
        .expect("ARC's entry");
    assert_eq!(index + 1, entries.len(), "ARC's entry is appended last");
    assert_eq!(entries[index]["matcher"], "run_shell_command");
    index
}

pub const VENDOR: common::Vendor = common::Vendor {
    id: VendorId::QwenCode,
    files,
    originals: |lane| {
        let [user, workspace] = files(lane);
        vec![(user, settings("user")), (workspace, settings("project"))]
    },
    installed: |value| {
        let index = arc_index(value);
        value["hooks"]["PreToolUse"][index]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .to_owned()
    },
    strip: |mut value| {
        let index = arc_index(&value);
        value["hooks"]["PreToolUse"]
            .as_array_mut()
            .unwrap()
            .remove(index);
        value
    },
    event: |cwd: &Path, session, tool_call, command| {
        json!({
            "session_id": session,
            "transcript_path": "/dev/null",
            "cwd": cwd,
            "hook_event_name": "PreToolUse",
            "timestamp": "2026-11-27T00:00:00Z",
            "permission_mode": "default",
            "tool_name": "run_shell_command",
            "tool_use_id": tool_call,
            "tool_input": {"command": command, "description": "Build the project", "is_background": false},
        })
    },
    reply: |reply, event| {
        let specific = &reply["hookSpecificOutput"];
        assert_eq!(specific["hookEventName"], "PreToolUse", "{reply}");
        // Allow keeps Qwen Code's usual permission checks and prompt.
        assert_eq!(specific["permissionDecision"], "allow", "{reply}");
        assert!(specific["permissionDecisionReason"].is_string(), "{reply}");
        let mut updated = specific["updatedInput"].clone();
        let managed = updated["command"].as_str().unwrap().to_owned();
        updated["command"] = event["tool_input"]["command"].clone();
        assert_eq!(updated, event["tool_input"], "only the command changes");
        managed
    },
};

#[test]
fn qwen_code_vnd_002_vnd_005_at_plg_01_install_health_and_verbatim_undo_restore_both_scopes() {
    let _serial = coordination::serial();
    common::install_round_trip(&VENDOR);
}

#[test]
fn qwen_code_vnd_009_at_plg_01_rewrite_waits_runs_once_unchanged_and_a_duplicate_joins_its_job() {
    let _serial = coordination::serial();
    common::rewrite_journey(&VENDOR);
}
