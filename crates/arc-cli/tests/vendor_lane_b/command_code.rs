//! Command Code through its installed settings entry
//! (commandcode.ai/docs/hooks): Guard on the documented PreToolUse
//! `permissionDecision: "deny"` and the Managed Launcher.
use super::common::{self, REDIRECT};
use crate::{
    coordination,
    vendor_lane_support::{json, snapshot, Lane},
};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Output};

/// The documented PreToolUse stdin object for one `shell_command` call.
fn event(lane: &Lane, tool: &str) -> Value {
    json!({
        "session_id": "cc-session-41d2",
        "transcript_path": lane.home().join(".commandcode/transcript.jsonl"),
        "cwd": lane.project,
        "hook_event_name": "PreToolUse",
        "permission_mode": "default",
        "tool_use_id": tool,
        "tool_name": "shell_command",
        "tool_display_name": "SHELL",
        "tool_input": {"command": "cargo build", "directory": lane.project},
    })
}

/// A user's settings with an existing hook, in the installer's canonical
/// form (contract.md "Byte identity").
fn settings() -> Vec<u8> {
    let value = json!({
        "model": "claude-sonnet",
        "hooks": {"PreToolUse": [{"matcher": "write|edit", "hooks": [
            {"type": "command", "command": "./.commandcode/hooks/guard-tools.sh", "timeout": 10}
        ]}]},
    });
    let mut bytes = serde_json::to_vec_pretty(&value).unwrap();
    bytes.push(b'\n');
    bytes
}

fn installed(path: &Path) -> String {
    let value: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let entries = value["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(
        entries[0]["matcher"], "write|edit",
        "the user's hook keeps its place"
    );
    let ours = entries.last().unwrap();
    assert_eq!(ours["hooks"][0]["type"], "command");
    ours["hooks"][0]["command"].as_str().unwrap().to_owned()
}

/// Command Code's documented PreToolUse block: exit 2, or
/// `permissionDecision: "deny"` on stdout.
fn blocks(reply: &Output) -> bool {
    reply.status.code() == Some(2)
        || serde_json::from_slice::<Value>(&reply.stdout)
            .is_ok_and(|reply| reply["hookSpecificOutput"]["permissionDecision"] == "deny")
}

/// The documented denial on stdout with exit 0, through Command Code's
/// host step: the tool never runs and nothing starts.
fn denied(lane: &Lane, command: &str, event: &Value) -> String {
    let (starts, jobs) = (lane.stub.count(), lane.jobs());
    let (reply, ran) = common::vendor_host(lane, command, event, &[], blocks);
    assert!(ran.is_none(), "a denied call runs nothing: {reply:?}");
    assert!(reply.status.success(), "{reply:?}");
    assert_eq!(
        (lane.stub.count(), lane.jobs()),
        (starts, jobs),
        "a denied command has zero starts"
    );
    let reply: Value = serde_json::from_slice(&reply.stdout).unwrap();
    let specific = &reply["hookSpecificOutput"];
    assert_eq!(specific["hookEventName"], "PreToolUse");
    assert_eq!(specific["permissionDecision"], "deny");
    let reason = specific["permissionDecisionReason"].as_str().unwrap();
    assert!(
        reason.contains("ARC Guard denied `cargo build`") && reason.contains(REDIRECT),
        "{reason}"
    );
    common::managed_from(reason)
}

/// (a) zero starts on deny, and the verbatim managed command waits on the
/// held Build permit, then runs once unchanged; (b) a duplicated event
/// yields one job; (d) switch-OFF pass-through and fail-open; (f) health.
#[test]
fn command_code_guard_denies_and_the_named_managed_command_runs_once_under_the_held_permit() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    let path = lane.home().join(".commandcode/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, settings()).unwrap();
    lane.arcctl_ok(&["hooks", "install", "command-code", "--scope", "user"]);
    let command = installed(&path);
    assert!(
        command.contains(" hooks run command-code # ARC Command Code hook id="),
        "{command}"
    );

    let expected = lane.direct("cargo build");
    let delivered = event(&lane, "call_cc_01");
    let managed = denied(&lane, &command, &delivered);
    assert!(
        managed.contains(" hook-exec --arc-event ")
            && managed.contains(" --arc-vendor command-code "),
        "{managed}"
    );
    for raw in ["cc-session-41d2", "call_cc_01"] {
        assert!(!managed.contains(raw), "no raw id: {managed}");
    }
    let again = denied(&lane, &command, &delivered);
    let key = |text: &str| text.split_once(" --arc-event ").unwrap().1[..64].to_owned();
    assert_eq!(
        key(&again),
        key(&managed),
        "a repeated delivery names the same event"
    );
    assert_ne!(
        key(&denied(&lane, &command, &event(&lane, "call_cc_02"))),
        key(&managed)
    );
    common::runs_once_under_the_held_permit(&lane, &managed, &expected);
    common::duplicate_joins_the_same_job(&lane, &again);
    common::attributed_without_raw_ids(
        &lane,
        "command-code",
        1,
        &["cc-session-41d2", "call_cc_01"],
    );

    // A read tool and a shell command ARC does not govern pass unchanged.
    let mut read = event(&lane, "call_cc_03");
    read["tool_name"] = json!("read_file");
    read["tool_display_name"] = json!("READ");
    let mut ls = event(&lane, "call_cc_04");
    ls["tool_input"]["command"] = json!("ls -la");
    let reply = lane.run_hook(&command, &json(&read), &lane.project);
    assert!(
        reply.status.success() && reply.stdout.is_empty(),
        "{reply:?}"
    );
    let (reply, ran) = common::vendor_host(&lane, &command, &ls, &[], blocks);
    assert!(
        reply.status.success() && reply.stdout.is_empty(),
        "{reply:?}"
    );
    assert!(ran.is_some_and(|ran| ran.status.success()));

    common::switch_off_passes_through(&lane, "command-code", &expected, || {
        common::vendor_host(&lane, &command, &event(&lane, "call_cc_05"), &[], blocks)
    });
    common::fails_open(&lane, &expected, |socket| {
        common::vendor_host(
            &lane,
            &command,
            &event(&lane, "call_cc_06"),
            &[(arc_core::ARC_SOCKET_PATH, socket)],
            blocks,
        )
    });
    common::health_passes(&lane, "command-code");
}

/// (c) install then uninstall restores the original bytes in both scopes,
/// the user's own hook unchanged and in place; (e) the notice before the
/// first write, a dry run that writes nothing and the verbatim Undo.
#[test]
fn command_code_install_and_uninstall_restore_both_scopes_with_consent_and_verbatim_undo() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    let user = lane.home().join(".commandcode/settings.json");
    let workspace = lane.project.join(".commandcode/settings.json");
    for path in [&user, &workspace] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, settings()).unwrap();
    }
    let files = [user.clone(), workspace.clone()];
    let before = snapshot(&files);
    let project = lane.project.to_str().unwrap();
    let user_undo = common::install_with_consent(
        &lane,
        &["hooks", "install", "command-code", "--scope", "user"],
        &files[..1],
    );
    assert_eq!(
        user_undo,
        "arcctl hooks uninstall command-code --scope user"
    );
    let workspace_undo = common::install_with_consent(
        &lane,
        &[
            "hooks",
            "install",
            "command-code",
            "--scope",
            "workspace",
            "--workspace",
            project,
        ],
        &files[1..],
    );
    installed(&user);
    installed(&workspace);
    common::run_verbatim(&lane, &user_undo);
    common::run_verbatim(&lane, &workspace_undo);
    assert_eq!(snapshot(&files), before, "original bytes in both scopes");
}

/// (g) `arcctl launch command-code -- cmd ...`: the Managed Launcher.
#[test]
fn command_code_launch_runs_the_fixture_agent_under_arc_management() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    common::launch_runs_the_agent_under_arc(&lane, "command-code", "cmd");
}
