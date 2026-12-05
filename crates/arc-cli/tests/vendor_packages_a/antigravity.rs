//! VND-003 antigravity: the build plugin (`plugins/package/antigravity.rs`
//! cites antigravity.google/docs/build-plugins, /docs/plugins and the
//! official plugin.json schema). The install places `arc/` in
//! `~/.gemini/config/plugins/` (user) or `.agents/plugins/` (workspace) and
//! edits no settings file; the hook is the `arc-hook` PreToolUse
//! `run_command` group in `hooks.json`.
use crate::{
    coordination,
    vendor_lane_support::{snapshot, Lane},
    vendor_packages_a_common as common,
};
use arc_ipc::plugins::VendorId;
use common::PackageVendor;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

const MANIFEST: &str = "plugin.json";
const HOOKS: &str = "hooks.json";

/// The recognized plugin.json keys of the official schema
/// (https://antigravity.google/schemas/v1/plugin.json, read 2026-11-28).
const PLUGIN_KEYS: &[&str] = &[
    "$schema",
    "name",
    "displayName",
    "display_name",
    "description",
    "version",
    "disabled",
    "logo",
    "suggestedPrompts",
    "suggested_prompts",
    "skills",
    "author",
    "homepage",
    "repository",
    "license",
    "keywords",
    "extensions",
    "source",
    "sourcePath",
    "source_path",
];
/// The lifecycle event keys a named hook group may hold (build-plugins,
/// Lifecycle hooks).
const GROUP_KEYS: &[&str] = &[
    "enabled",
    "PreToolUse",
    "PostToolUse",
    "Stop",
    "SessionStart",
    "PreInvocation",
    "PostInvocation",
];

fn check_files(files: &BTreeMap<String, Vec<u8>>) {
    let manifest: Value = serde_json::from_slice(&files[MANIFEST]).unwrap();
    for key in manifest.as_object().unwrap().keys() {
        assert!(
            PLUGIN_KEYS.contains(&key.as_str()),
            "plugin.json has undocumented key {key}"
        );
    }
    assert_eq!(manifest["name"], "arc");
    assert_eq!(
        manifest["$schema"],
        "https://antigravity.google/schemas/v1/plugin.json"
    );
    assert!(manifest["version"].is_string());
    let hooks: Value = serde_json::from_slice(&files[HOOKS]).unwrap();
    let groups = hooks.as_object().unwrap();
    assert_eq!(
        groups.keys().collect::<Vec<_>>(),
        ["arc-hook"],
        "ARC's named group"
    );
    let group = groups["arc-hook"].as_object().unwrap();
    for key in group.keys() {
        assert!(
            GROUP_KEYS.contains(&key.as_str()),
            "hooks.json group has undocumented key {key}"
        );
    }
    assert_eq!(group["PreToolUse"][0]["matcher"], "run_command");
    assert_eq!(group["PreToolUse"][0]["hooks"][0]["type"], "command");
    assert_eq!(
        group["PreToolUse"][0]["hooks"][0]["command"],
        "arcctl hooks run antigravity"
    );
}

fn hook_command(value: &Value) -> String {
    value["arc-hook"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn event(cwd: &Path, session: &str, tool_call: &str, command: &str) -> Value {
    // Antigravity names no tool call id; the step index stands for the call.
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
}

fn reply(reply: &Value, event: &Value) -> String {
    assert_eq!(reply["decision"], "allow", "{reply}");
    let overwrite = reply["overwrite"].as_object().unwrap();
    assert_eq!(overwrite.len(), 1, "only CommandLine is merged: {reply}");
    let managed = overwrite["CommandLine"].as_str().unwrap().to_owned();
    assert_ne!(json!(managed), event["toolCall"]["args"]["CommandLine"]);
    managed
}

const VENDOR: PackageVendor = PackageVendor {
    id: VendorId::Antigravity,
    generated: &[MANIFEST, HOOKS],
    user_root: ".gemini/config/plugins/arc",
    workspace_root: Some(".agents/plugins/arc"),
    settings: None,
    hook: Some((HOOKS, hook_command)),
    event,
    reply,
    attribution: "vendor_ext='antigravity'",
    check_files,
};

#[test]
fn vnd_003_antigravity_package_generates_installs_governs_and_undo_restores() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    common::generation(&lane, &VENDOR);
    common::double_hook_refusal(&lane, &VENDOR);

    // An unrelated user file beside the plugin directory is never touched.
    let other = lane.home().join(".gemini/config/other.json");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    let original = b"{\"theme\":\"dark\",\"n\":1.50}\n";
    fs::write(&other, original).unwrap();
    let user_root = lane.home().join(VENDOR.user_root);
    let workspace_root = lane.project.join(VENDOR.workspace_root.unwrap());
    let mut paths = vec![other.clone()];
    for root in [&user_root, &workspace_root] {
        for file in VENDOR.generated {
            paths.push(root.join(file));
        }
    }
    let before = snapshot(&paths);

    let (undo_user, _) = common::install(&lane, &VENDOR, "user", None);
    let project = lane.project.to_str().unwrap();
    let (undo_workspace, _) =
        common::install(&lane, &VENDOR, "workspace", Some(Path::new(project)));

    common::hook_journey(&lane, &VENDOR);
    common::undo_verbatim(&lane, &[undo_user, undo_workspace], &before);
    assert!(!user_root.exists(), "the user plugin is removed");
    assert!(!workspace_root.exists(), "the workspace plugin is removed");
    assert_eq!(
        fs::read(&other).unwrap(),
        original,
        "the unrelated file is byte-exact"
    );
}
