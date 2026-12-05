//! VND-003 claude-code: the plugin in a local-directory marketplace
//! (`plugins/package/claude_code.rs` cites code.claude.com/docs/en
//! plugins-reference, plugin-marketplaces and settings-reference). The
//! install registers only `extraKnownMarketplaces.arc-local` (a `directory`
//! source) and `enabledPlugins["arc@arc-local"]` in the scope's
//! `.claude/settings.json`, and writes no `~/.claude/plugins` internal state.
use crate::{
    coordination,
    vendor_lane_support::{snapshot, Lane},
    vendor_packages_a_common as common,
};
use arc_ipc::plugins::VendorId;
use common::PackageVendor;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

const MARKETPLACE: &str = ".claude-plugin/marketplace.json";
const PLUGIN: &str = "plugins/arc/.claude-plugin/plugin.json";
const HOOKS: &str = "plugins/arc/hooks/hooks.json";

/// The documented top-level keys of a marketplace.json (Marketplace
/// reference).
const MARKETPLACE_KEYS: &[&str] = &[
    "$schema",
    "name",
    "owner",
    "description",
    "version",
    "metadata",
    "forceRemoveDeletedPlugins",
    "allowCrossMarketplaceDependenciesOn",
    "renames",
    "plugins",
];
/// The documented top-level keys of a plugin.json (Plugin manifest
/// reference, Fields table).
const PLUGIN_KEYS: &[&str] = &[
    "$schema",
    "name",
    "displayName",
    "version",
    "description",
    "author",
    "homepage",
    "repository",
    "license",
    "keywords",
    "metadata",
    "defaultEnabled",
    "engines",
    "dependencies",
    "network",
    "userConfig",
    "types",
    "channels",
    "commands",
    "agents",
    "hooks",
    "mcpServers",
    "skills",
    "outputStyles",
    "monitors",
    "lspServers",
];

fn object(files: &BTreeMap<String, Vec<u8>>, path: &str, allowed: &[&str]) -> Value {
    let value: Value = serde_json::from_slice(&files[path]).unwrap();
    let map = value.as_object().unwrap();
    for key in map.keys() {
        assert!(
            allowed.contains(&key.as_str()),
            "{path} has undocumented key {key}"
        );
    }
    value
}

fn check_files(files: &BTreeMap<String, Vec<u8>>) {
    let marketplace = object(files, MARKETPLACE, MARKETPLACE_KEYS);
    assert_eq!(marketplace["name"], "arc-local");
    assert_eq!(marketplace["owner"]["name"], "ARC");
    let plugins = marketplace["plugins"].as_array().unwrap();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["name"], "arc");
    assert_eq!(plugins[0]["source"], "./plugins/arc");
    let plugin = object(files, PLUGIN, PLUGIN_KEYS);
    assert_eq!(plugin["name"], "arc");
    assert!(plugin["version"].is_string());
    // hooks.json wraps the event map in a top-level "hooks" key.
    let hooks: Value = serde_json::from_slice(&files[HOOKS]).unwrap();
    assert_eq!(
        hooks.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["hooks"]
    );
    assert_eq!(hooks["hooks"]["PreToolUse"][0]["matcher"], "Bash");
    assert_eq!(
        hooks["hooks"]["PreToolUse"][0]["hooks"][0]["type"],
        "command"
    );
    assert_eq!(
        hooks["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
        "arcctl hooks run claude-code"
    );
}

fn hook_command(value: &Value) -> String {
    value["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn event(cwd: &Path, session: &str, tool_call: &str, command: &str) -> Value {
    json!({
        "session_id": session,
        "transcript_path": "/dev/null",
        "cwd": cwd,
        "hook_event_name": "PreToolUse",
        "permission_mode": "bypassPermissions",
        "tool_name": "Bash",
        "tool_input": {"command": command, "description": "Build the Rust project"},
        "tool_use_id": tool_call,
    })
}

fn reply(reply: &Value, event: &Value) -> String {
    let mut updated = reply["hookSpecificOutput"]["updatedInput"].clone();
    let managed = updated["command"].as_str().unwrap().to_owned();
    updated["command"] = event["tool_input"]["command"].clone();
    assert_eq!(updated, event["tool_input"], "only the command changes");
    managed
}

const VENDOR: PackageVendor = PackageVendor {
    id: VendorId::ClaudeCode,
    generated: &[MARKETPLACE, PLUGIN, HOOKS],
    user_root: ".claude/arc-marketplace",
    workspace_root: Some(".claude/arc-marketplace"),
    settings: Some(".claude/settings.json"),
    hook: Some((HOOKS, hook_command)),
    event,
    reply,
    attribution: "vendor='claude-code'",
    check_files,
};

#[test]
fn vnd_003_claude_code_package_generates_installs_governs_and_undo_restores() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    common::generation(&lane, &VENDOR);
    common::double_hook_refusal(&lane, &VENDOR);

    // The user's settings in a non-canonical form: the package's byte-exact
    // registration must return it unchanged, and an unrelated user file is
    // never touched. No ~/.claude/plugins internal state is written.
    let user_settings = lane.home().join(".claude/settings.json");
    let claude_md = lane.home().join(".claude/CLAUDE.md");
    let workspace_settings = lane.project.join(".claude/settings.json");
    fs::create_dir_all(user_settings.parent().unwrap()).unwrap();
    let original = b"{\"model\":\"opus\",\"permissions\":{\"allow\":[\"Bash(ls)\"]}}\n";
    fs::write(&user_settings, original).unwrap();
    fs::write(&claude_md, b"user notes\n").unwrap();
    let user_root = lane.home().join(VENDOR.user_root);
    let workspace_root = lane.project.join(VENDOR.workspace_root.unwrap());
    let mut paths = vec![
        user_settings.clone(),
        claude_md.clone(),
        workspace_settings.clone(),
    ];
    for root in [&user_root, &workspace_root] {
        for file in VENDOR.generated {
            paths.push(root.join(file));
        }
    }
    let before = snapshot(&paths);

    let (undo_user, _) = common::install(&lane, &VENDOR, "user", None);
    // Only the two documented settings keys were registered.
    let registered: Value = serde_json::from_slice(&fs::read(&user_settings).unwrap()).unwrap();
    assert_eq!(registered["model"], "opus", "the user's value stays");
    assert_eq!(registered["enabledPlugins"]["arc@arc-local"], true);
    assert_eq!(
        registered["extraKnownMarketplaces"]["arc-local"]["source"]["source"],
        "directory"
    );
    assert_eq!(
        registered["extraKnownMarketplaces"]["arc-local"]["source"]["path"],
        user_root.display().to_string()
    );
    assert!(
        !lane.home().join(".claude/plugins").exists(),
        "no internal state"
    );

    let project = lane.project.to_str().unwrap();
    let (undo_workspace, _) =
        common::install(&lane, &VENDOR, "workspace", Some(Path::new(project)));
    let ws: Value = serde_json::from_slice(&fs::read(&workspace_settings).unwrap()).unwrap();
    assert_eq!(ws["enabledPlugins"]["arc@arc-local"], true);

    common::hook_journey(&lane, &VENDOR);
    common::undo_verbatim(&lane, &[undo_user, undo_workspace], &before);
    assert!(!user_root.exists(), "the user package is removed");
    assert!(!workspace_root.exists(), "the workspace package is removed");
    assert_eq!(
        fs::read(&user_settings).unwrap(),
        original,
        "byte-exact settings"
    );
    assert!(
        !workspace_settings.exists(),
        "the settings file ARC created is removed"
    );

    // QA blocker 3: a user settings file that already held only an empty
    // object is the user's own, so the Undo keeps it byte for byte.
    let empty = b"{\n}\n";
    fs::write(&user_settings, empty).unwrap();
    let before = snapshot(std::slice::from_ref(&user_settings));
    let (undo_user, _) = common::install(&lane, &VENDOR, "user", None);
    let registered: Value = serde_json::from_slice(&fs::read(&user_settings).unwrap()).unwrap();
    assert_eq!(registered["enabledPlugins"]["arc@arc-local"], true);
    common::undo_verbatim(&lane, &[undo_user], &before);
    assert_eq!(
        fs::read(&user_settings).unwrap(),
        empty,
        "the user's file stays"
    );
}
