//! Exercise the real shared CLI dispatcher against isolated vendor settings.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

struct Fixture(std::path::PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
}

fn invoke(root: &Path, workspace: &Path, vendor: &str, scope: &str, action: &str) {
    let stderr = root.join("dispatcher-stderr");
    let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
    command
        .args(["hooks", action, vendor, "--scope", scope])
        .env_clear()
        .env("HOME", root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(fs::File::create(&stderr).unwrap()));
    if scope == "workspace" {
        command.arg("--workspace").arg(workspace);
    }
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    let mut child = command.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{vendor} {scope} {action} dispatcher did not exit");
        }
        std::thread::yield_now();
    };
    assert!(
        status.success(),
        "{vendor} {scope} {action}: {}",
        fs::read_to_string(stderr).unwrap()
    );
}

#[test]
fn real_cli_dispatches_both_installers_for_user_and_workspace() {
    let fixture = Fixture(std::path::PathBuf::from("/tmp").join(format!(
        "arc-dispatch-install-{}",
        arc_core::process_identity::random_job_id().unwrap()
    )));
    let home = fixture.0.join("home");
    let workspace = fixture.0.join("workspace");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&workspace).unwrap();
    for (vendor, directory, filename, source, key) in [
        (
            "claude",
            ".claude",
            "settings.json",
            include_str!("../fixtures/agent_hooks/claude/settings.json"),
            "PreToolUse",
        ),
        (
            "cursor",
            ".cursor",
            "hooks.json",
            include_str!("../fixtures/agent_hooks/cursor/user.json"),
            "preToolUse",
        ),
    ] {
        for scope in ["user", "workspace"] {
            let root = if scope == "user" { &home } else { &workspace };
            let directory = root.join(directory);
            fs::create_dir_all(&directory).unwrap();
            let path = directory.join(filename);
            fs::write(&path, source).unwrap();
            let original: Value = serde_json::from_str(source).unwrap();
            invoke(&home, &workspace, vendor, scope, "install");
            let installed: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let entries = installed["hooks"][key].as_array().unwrap();
            let previous = original["hooks"][key].as_array().unwrap();
            assert_eq!(&entries[..previous.len()], previous);
            assert_eq!(entries.len(), previous.len() + 1);
            invoke(&home, &workspace, vendor, scope, "install");
            assert_eq!(
                serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
                installed
            );
            invoke(&home, &workspace, vendor, scope, "uninstall");
            invoke(&home, &workspace, vendor, scope, "uninstall");
            assert_eq!(
                serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
                original
            );
        }
    }
}

/// Codex settings in the form the installer writes (sorted keys, two-space
/// indent, trailing newline), so the round trip is checked byte for byte.
const CODEX_WITH_PRE_TOOL_USE: &str = r#"{
  "hooks": {
    "PreToolUse": [
      {
        "hooks": [
          {
            "command": "echo first",
            "timeout": 5,
            "type": "command"
          }
        ],
        "matcher": "Bash"
      },
      {
        "hooks": [
          {
            "command": "echo second",
            "type": "command"
          }
        ],
        "matcher": "apply_patch"
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "command": "echo stop",
            "type": "command"
          }
        ]
      }
    ]
  },
  "model": {
    "big": 12345678901234567890,
    "ratio": 1.0e3
  }
}
"#;
const CODEX_WITHOUT_PRE_TOOL_USE: &str = r#"{
  "hooks": {
    "PostToolUse": [
      {
        "hooks": [
          {
            "command": "echo after",
            "type": "command"
          }
        ],
        "matcher": "Bash"
      }
    ]
  },
  "theme": "dark"
}
"#;

/// VND-002 item 2 and VND-005 item 2: built `arcctl hooks install codex` and
/// `uninstall codex` in the user scope (the fixture's HOME, never the
/// account's) and the workspace scope, from a file with a user PreToolUse
/// list and from one with no PreToolUse key. Install appends ARC's one entry
/// after the user's hooks and keeps every other setting; uninstall restores
/// the original bytes exactly and removes the identity sidecar.
#[test]
fn vnd_002_vnd_005_codex_installs_and_uninstalls_in_user_and_workspace_scopes() {
    let fixture = Fixture(std::path::PathBuf::from("/tmp").join(format!(
        "arc-dispatch-codex-{}",
        arc_core::process_identity::random_job_id().unwrap()
    )));
    let home = fixture.0.join("home");
    let workspace = fixture.0.join("workspace");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&workspace).unwrap();
    for scope in ["user", "workspace"] {
        let root = if scope == "user" { &home } else { &workspace };
        let path = root.join(".codex/hooks.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for source in [CODEX_WITH_PRE_TOOL_USE, CODEX_WITHOUT_PRE_TOOL_USE] {
            fs::write(&path, source).unwrap();
            let original: Value = serde_json::from_str(source).unwrap();
            invoke(&home, &workspace, "codex", scope, "install");
            let installed: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let entries = installed["hooks"]["PreToolUse"].as_array().unwrap();
            let previous = original["hooks"]["PreToolUse"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            assert_eq!(&entries[..previous.len()], previous, "{scope}: user order");
            assert_eq!(entries.len(), previous.len() + 1, "{scope}");
            let arc = &entries[previous.len()];
            assert_eq!(arc["matcher"], "Bash");
            let command = arc["hooks"][0]["command"].as_str().unwrap();
            assert!(command.contains(" hooks run codex # ARC Codex hook id="));
            // Every other setting and event is unchanged.
            let mut rest = installed.clone();
            if previous.is_empty() {
                rest["hooks"].as_object_mut().unwrap().remove("PreToolUse");
            } else {
                rest["hooks"]["PreToolUse"].as_array_mut().unwrap().pop();
            }
            assert_eq!(rest, original, "{scope}: unrelated settings");
            let sidecar = root.join(".codex/hooks.json.arc-codex-id");
            assert!(sidecar.is_file(), "{scope}");
            invoke(&home, &workspace, "codex", scope, "install");
            assert_eq!(
                serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
                installed
            );
            invoke(&home, &workspace, "codex", scope, "uninstall");
            invoke(&home, &workspace, "codex", scope, "uninstall");
            assert_eq!(fs::read_to_string(&path).unwrap(), source, "{scope}");
            assert!(!sidecar.exists(), "{scope}");
        }
    }
}
