//! An entry shape carrying a JSON number (`"timeout": 30`) is still ARC's
//! after the settings are re-parsed: a second install changes no byte, health
//! finds it, and uninstall removes it.
use super::{
    configure, identity_path, installed_command, Directory, HookContext, InstallAction,
    JsonHookSpec, MARKER,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

fn timed_entry(command: &str) -> Value {
    json!({"matcher": "Bash", "hooks": [{"type": "command", "command": command, "timeout": 30}]})
}

const TIMED: JsonHookSpec = JsonHookSpec {
    id: "fixture-vendor",
    command_suffix: " hooks run fixture-vendor # ARC Fixture hook",
    marker: MARKER,
    entries_path: &["hooks", "PreToolUse"],
    entry: timed_entry,
};

fn run(action: InstallAction, settings: &Path, context: &HookContext) {
    configure(&TIMED, action, settings, context).unwrap();
}

#[test]
fn an_entry_with_a_number_still_matches_after_a_reparse() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    let original = "{\n  \"hooks\": {\n    \"PreToolUse\": [\n      {\n        \"hooks\": [\n          {\n            \"command\": \"echo mine\",\n            \"timeout\": 1.0e1,\n            \"type\": \"command\"\n          }\n        ],\n        \"matcher\": \"Bash\"\n      }\n    ]\n  }\n}\n";
    fs::write(&settings, original).unwrap();

    run(InstallAction::Install, &settings, &context);
    let installed = fs::read(&settings).unwrap();
    let document: Value = serde_json::from_slice(&installed).unwrap();
    assert_eq!(document["hooks"]["PreToolUse"].as_array().unwrap().len(), 2);
    assert_eq!(
        document["hooks"]["PreToolUse"][1]["hooks"][0]["timeout"],
        30
    );
    // The user's own lexeme is kept.
    assert!(String::from_utf8_lossy(&installed).contains("1.0e1"));

    // Re-parsed, ARC's entry is recognised: no duplicate, no byte changed.
    run(InstallAction::Install, &settings, &context);
    assert_eq!(fs::read(&settings).unwrap(), installed);
    let (position, command) = installed_command(&TIMED, &settings).expect("health finds it");
    assert_eq!(position, 2);
    assert!(command.contains(" hooks run fixture-vendor # ARC Fixture hook id="));

    run(InstallAction::Uninstall, &settings, &context);
    assert_eq!(fs::read_to_string(&settings).unwrap(), original);
    assert!(!identity_path(&TIMED, &settings).exists());
}
