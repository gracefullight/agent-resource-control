//! VND-005 item 2 regression: a Codex uninstall removes exactly the hook
//! containers (and the file) ARC's install created, and restores a file whose
//! containers already existed byte for byte. Works in workspace scope under a
//! private temporary directory, so it reads no HOME or CODEX_HOME.
use super::super::super::super::{HookContext, InstallAction, Scope};
use super::super::configure;
use super::{identity_path, missing, prune, read_identity};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        let random = arc_core::process_identity::random_job_id().unwrap();
        let path = std::env::temp_dir().join(format!("arc-codex-created-{}", &random[..16]));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn context(&self) -> HookContext {
        let executable = self.0.join("bin/arcctl");
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(&executable, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        HookContext {
            executable: Some(executable),
        }
    }

    fn workspace(&self) -> PathBuf {
        let workspace = self.0.join("workspace");
        fs::create_dir_all(workspace.join(".codex")).unwrap();
        workspace
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(action: InstallAction, workspace: &Path, context: &HookContext) {
    configure(action, Scope::Workspace, Some(workspace), context).unwrap();
}

/// Install then uninstall from `original` (None: no file) and return the
/// bytes after uninstall (None: no file).
fn round_trip(original: Option<&str>) -> (Value, Option<String>) {
    let directory = Directory::new();
    let context = directory.context();
    let workspace = directory.workspace();
    let settings = workspace.join(".codex/hooks.json");
    if let Some(original) = original {
        fs::write(&settings, original).unwrap();
    }
    run(InstallAction::Install, &workspace, &context);
    let installed = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    run(InstallAction::Uninstall, &workspace, &context);
    assert!(!identity_path(&settings).exists());
    (installed, fs::read_to_string(&settings).ok())
}

#[test]
fn uninstall_removes_the_pre_tool_use_key_arc_created_and_keeps_the_other_events() {
    let original = "{\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"command\": \"echo stop\",\n            \"type\": \"command\"\n          }\n        ]\n      }\n    ]\n  },\n  \"model\": \"o3\"\n}\n";
    let (installed, after) = round_trip(Some(original));
    assert_eq!(
        installed["hooks"]["PreToolUse"].as_array().unwrap().len(),
        1
    );
    assert_eq!(after.as_deref(), Some(original));
}

#[test]
fn uninstall_removes_the_hooks_object_arc_created() {
    let original = "{\n  \"model\": \"o3\"\n}\n";
    let (installed, after) = round_trip(Some(original));
    assert!(installed["hooks"]["PreToolUse"].is_array());
    assert_eq!(after.as_deref(), Some(original));
}

#[test]
fn uninstall_removes_the_settings_file_arc_created() {
    let (installed, after) = round_trip(None);
    assert_eq!(
        installed["hooks"]["PreToolUse"].as_array().unwrap().len(),
        1
    );
    assert_eq!(after, None);
}

#[test]
fn uninstall_keeps_a_pre_existing_empty_pre_tool_use_list() {
    let original = "{\n  \"hooks\": {\n    \"PreToolUse\": []\n  }\n}\n";
    let (_, after) = round_trip(Some(original));
    assert_eq!(after.as_deref(), Some(original));
}

#[test]
fn a_user_hook_added_after_install_keeps_the_created_container() {
    let directory = Directory::new();
    let context = directory.context();
    let workspace = directory.workspace();
    let settings = workspace.join(".codex/hooks.json");
    run(InstallAction::Install, &workspace, &context);
    let identity = read_identity(Some(&fs::read(identity_path(&settings)).unwrap()))
        .unwrap()
        .unwrap();
    assert_eq!(identity.created, ["hooks", "PreToolUse"]);
    assert!(identity.created_file);
    let mut document: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    document["hooks"]["PreToolUse"]
        .as_array_mut()
        .unwrap()
        .push(json!({"matcher": "Bash", "hooks": [{"type": "command", "command": "echo mine"}]}));
    fs::write(&settings, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
    run(InstallAction::Uninstall, &workspace, &context);
    let left: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert_eq!(
        left,
        json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "echo mine"}]}]}})
    );
}

#[test]
fn missing_and_prune_work_on_suffixes_of_the_documented_path() {
    assert_eq!(missing(&json!({})), ["hooks", "PreToolUse"]);
    assert_eq!(missing(&json!({"hooks": {}})), ["PreToolUse"]);
    assert!(missing(&json!({"hooks": {"PreToolUse": []}})).is_empty());
    let created = ["hooks".to_owned(), "PreToolUse".to_owned()];
    let mut both = json!({"hooks": {"PreToolUse": []}, "x": 1});
    assert!(prune(&mut both, &created));
    assert_eq!(both, json!({"x": 1}));
    let mut other_event = json!({"hooks": {"PreToolUse": [], "Stop": []}});
    assert!(prune(&mut other_event, &created));
    assert_eq!(other_event, json!({"hooks": {"Stop": []}}));
    let mut not_created = json!({"hooks": {"PreToolUse": []}});
    assert!(!prune(&mut not_created, &[]));
    assert_eq!(not_created, json!({"hooks": {"PreToolUse": []}}));
}

#[test]
fn an_identity_naming_anything_but_a_path_suffix_is_refused() {
    let command =
        "'/b/arcctl' hooks run codex # ARC Codex hook id=0123456789abcdef0123456789abcdef";
    let record = |extra: Value| {
        let mut value = json!({"id": "0123456789abcdef0123456789abcdef", "commands": [command]});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::to_vec(&value).unwrap()
    };
    assert!(read_identity(Some(&record(json!({})))).unwrap().is_some());
    assert!(read_identity(Some(&record(json!({"created": ["PreToolUse"]})))).is_ok());
    for bad in [
        json!({"created": ["hooks"]}),
        json!({"created": []}),
        json!({"created": ["x", "hooks", "PreToolUse"]}),
        json!({"created_file": true, "created": ["PreToolUse"]}),
        json!({"created_file": false}),
    ] {
        assert!(read_identity(Some(&record(bad.clone()))).is_err(), "{bad}");
    }
}
