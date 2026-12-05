//! Antigravity through its installed hook (ARC's `arc-hook` in
//! `~/.gemini/config/hooks.json` and `<p>/.agents/hooks.json`, PreToolUse
//! `run_command`, `{"decision": "allow", "overwrite": {"CommandLine"}}`).
use crate::{coordination, vendor_lane_a_common as common, vendor_lane_support::Lane};
use arc_ipc::plugins::VendorId;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const NAME: &str = "arc-hook";

fn files(lane: &Lane) -> [PathBuf; 2] {
    [
        lane.home().join(".gemini/config/hooks.json"),
        lane.project.join(".agents/hooks.json"),
    ]
}

/// The user's named hooks, as the hooks page shows them.
fn hooks(name: &str) -> Value {
    json!({
        "my-linter-hook": {"PostToolUse": [{"matcher": "run_command", "hooks": [{"type": "command", "command": "./scripts/lint.sh", "timeout": 10}]}]},
        "safety-gate": {"enabled": false, "PreToolUse": [{"matcher": "run_command", "hooks": [{"command": format!("./scripts/{name}-safety.sh")}]}]},
        "session-init": {"SessionStart": [{"type": "command", "command": "./scripts/init-env.sh"}]},
    })
}

fn entry(value: &Value) -> &Value {
    let arc = value[NAME].as_object().expect("ARC's named hook");
    assert_eq!(arc.len(), 1, "{arc:?}");
    let entries = arc["PreToolUse"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["matcher"], "run_command");
    &entries[0]
}

pub const VENDOR: common::Vendor = common::Vendor {
    id: VendorId::Antigravity,
    files,
    originals: |lane| {
        let [user, workspace] = files(lane);
        vec![(user, hooks("user")), (workspace, hooks("project"))]
    },
    installed: |value| {
        entry(value)["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .to_owned()
    },
    strip: |mut value| {
        entry(&value);
        value.as_object_mut().unwrap().remove(NAME);
        value
    },
    event: |cwd: &Path, session, tool_call, command| {
        // Antigravity names no tool call id; the step index stands for the
        // call, derived here from the fixture's tool call text.
        let step = tool_call.bytes().map(u64::from).sum::<u64>();
        json!({
            "toolCall": {"name": "run_command", "args": {
                "CommandLine": command, "Cwd": cwd, "WaitMsBeforeAsync": 5000}},
            "stepIdx": step,
            "conversationId": session,
            "workspacePaths": [cwd],
            "transcriptPath": "/dev/null",
            "artifactDirectoryPath": "/dev/null",
            "modelName": "gemini-3.6-flash-medium",
            "lastUserInput": "build it",
        })
    },
    reply: |reply, event| {
        assert_eq!(reply["decision"], "allow", "{reply}");
        let overwrite = reply["overwrite"].as_object().unwrap();
        assert_eq!(overwrite.len(), 1, "only CommandLine is merged: {reply}");
        let managed = overwrite["CommandLine"].as_str().unwrap().to_owned();
        assert_ne!(json!(managed), event["toolCall"]["args"]["CommandLine"]);
        managed
    },
};

#[test]
fn antigravity_vnd_002_vnd_005_at_plg_01_install_health_and_verbatim_undo_restore_both_scopes() {
    let _serial = coordination::serial();
    common::install_round_trip(&VENDOR);
}

#[test]
fn antigravity_vnd_009_at_plg_01_rewrite_waits_runs_once_unchanged_and_a_duplicate_joins_its_job() {
    let _serial = coordination::serial();
    common::rewrite_journey(&VENDOR);
}
