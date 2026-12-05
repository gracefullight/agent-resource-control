//! AT-PLG-01 item 3 and G-03 item 1: the hooks of all 11 vendors, installed
//! by built `arcctl hooks install <vendor> --scope user` into one temporary
//! HOME, each reach the one resident daemon.
//!
//! Each vendor's entry point is the command its installed artifact runs:
//! the hook command written in its documented settings or hook file, or,
//! for the generated Pi and OpenCode extensions and the DeepSeek Harness
//! Cordis plugin, the `'<arcctl>' hooks run <vendor>` those files embed
//! (their bun-hosted loading is proven in `vendor_lane_b` and
//! `vendor_lane_c`). The events are the documented payload shapes the lane
//! tests use; no live vendor session is run or claimed. The answer names
//! the managed command: a rewrite for Rewrite vendors, a Guard denial's
//! named command for Kiro, Command Code and DeepSeek Harness.
use crate::{composition, plugins_daemon::Daemon};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Output};

#[derive(Clone, Copy, Debug)]
pub enum Vendor {
    Existing(composition::Vendor),
    Antigravity,
    GrokBuild,
    Kiro,
    QwenCode,
    DeepseekHarness,
    Pi,
    CommandCode,
    Opencode,
}

/// All 11, in `VendorId::ALL` order.
pub const ALL: [Vendor; 11] = [
    Vendor::Existing(composition::Vendor::Claude),
    Vendor::Existing(composition::Vendor::Codex),
    Vendor::Existing(composition::Vendor::Cursor),
    Vendor::Antigravity,
    Vendor::GrokBuild,
    Vendor::Kiro,
    Vendor::QwenCode,
    Vendor::DeepseekHarness,
    Vendor::Pi,
    Vendor::CommandCode,
    Vendor::Opencode,
];

const REDIRECT: &str = "Run exactly this command instead, unchanged: ";

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
        .unwrap()
}

fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("{value}"))
        .to_owned()
}

fn quoted(path: &str) -> String {
    format!("'{}'", path.replace('\'', "'\\''"))
}

/// The `// arc-extension-v1 {..}` marker's command in a generated file.
fn extension_command(path: &Path) -> String {
    let source = fs::read_to_string(path).unwrap();
    let marker = source
        .lines()
        .find_map(|line| line.strip_prefix("// arc-extension-v1 "))
        .unwrap_or_else(|| panic!("no ARC marker in {}", path.display()));
    text(&serde_json::from_str::<Value>(marker).unwrap()["command"])
}

/// The arcctl the DeepSeek Harness plugin ARC's profile-layer patch
/// registers spawns, as `'<arcctl>' hooks run deepseek-harness`.
fn deepseek_command(home: &Path) -> String {
    let patch = fs::read_to_string(home.join(".dsh/cordis.patch.yml")).unwrap();
    let row = patch
        .lines()
        .skip_while(|line| *line != "    - id: arc-guard")
        .nth(1)
        .unwrap_or_else(|| panic!("no ARC row: {patch}"));
    let plugin = row
        .strip_prefix("      name: '")
        .and_then(|name| name.strip_suffix('\''))
        .unwrap()
        .replace("''", "'");
    let source = fs::read_to_string(plugin).unwrap();
    assert!(
        source.contains("spawn(ARCCTL, ['hooks', 'run', 'deepseek-harness']"),
        "{source}"
    );
    let arcctl = source
        .lines()
        .find_map(|line| line.strip_prefix("const ARCCTL = "))
        .unwrap();
    let arcctl: String = serde_json::from_str(arcctl).unwrap();
    format!("{} hooks run deepseek-harness", quoted(&arcctl))
}

fn last_command(entries: &Value) -> String {
    text(&entries.as_array().unwrap().last().unwrap()["hooks"][0]["command"])
}

/// The managed command a Guard denial names.
fn named(reason: &str) -> String {
    assert!(
        reason.contains("ARC Guard denied `cargo build`"),
        "{reason}"
    );
    let (_, managed) = reason.trim_end().rsplit_once(REDIRECT).unwrap();
    managed.to_owned()
}

fn rewritten(updated: &Value, input: &Value) -> String {
    let mut restored = updated.clone();
    let command = text(&restored["command"]);
    restored["command"] = input["command"].clone();
    assert_eq!(&restored, input, "only the command changes");
    command
}

impl Vendor {
    pub fn spelling(self) -> &'static str {
        match self {
            Self::Existing(composition::Vendor::Claude) => "claude",
            Self::Existing(composition::Vendor::Codex) => "codex",
            Self::Existing(composition::Vendor::Cursor) => "cursor",
            Self::Antigravity => "antigravity",
            Self::GrokBuild => "grok-build",
            Self::Kiro => "kiro",
            Self::QwenCode => "qwen-code",
            Self::DeepseekHarness => "deepseek-harness",
            Self::Pi => "pi",
            Self::CommandCode => "command-code",
            Self::Opencode => "opencode",
        }
    }

    /// Install through built `arcctl` and return the installed entry point.
    pub fn install(self, daemon: &Daemon, project: &Path) -> String {
        if let Self::Existing(vendor) = self {
            return vendor.install(daemon, project);
        }
        let mut install = daemon.arcctl(project);
        install.args(["hooks", "install", self.spelling(), "--scope", "user"]);
        let output = daemon.output(&mut install, "arcctl hooks install");
        assert!(output.status.success(), "{self:?}: {output:?}");
        let home = &daemon.home;
        let command = match self {
            Self::Existing(_) => unreachable!(),
            Self::Antigravity => text(
                &read(&home.join(".gemini/config/hooks.json"))["arc-hook"]["PreToolUse"][0]
                    ["hooks"][0]["command"],
            ),
            Self::GrokBuild => {
                last_command(&read(&home.join(".grok/hooks/arc.json"))["hooks"]["PreToolUse"])
            }
            Self::Kiro => text(
                &read(&home.join(".kiro/hooks/arc-guard.json"))["hooks"][0]["action"]["command"],
            ),
            Self::QwenCode => {
                last_command(&read(&home.join(".qwen/settings.json"))["hooks"]["PreToolUse"])
            }
            Self::DeepseekHarness => deepseek_command(home),
            Self::Pi => extension_command(&home.join(".pi/agent/extensions/arc-pi.ts")),
            Self::CommandCode => {
                last_command(&read(&home.join(".commandcode/settings.json"))["hooks"]["PreToolUse"])
            }
            Self::Opencode => {
                extension_command(&home.join(".config/opencode/plugins/arc-opencode.ts"))
            }
        };
        assert!(
            command.contains(&format!(" hooks run {}", self.spelling())),
            "{self:?}: {command}"
        );
        command
    }

    /// The vendor's documented pre-execution payload for `cargo build`.
    pub fn event(self, project: &Path) -> Value {
        let session = format!("{}-session-at-plg-01", self.spelling());
        let call = format!("{}-call-at-plg-01", self.spelling());
        match self {
            Self::Existing(vendor) => vendor.event(project),
            Self::Antigravity => json!({
                "toolCall": {"name": "run_command", "args": {
                    "CommandLine": "cargo build", "Cwd": project, "WaitMsBeforeAsync": 5000}},
                "stepIdx": 3, "conversationId": session, "workspacePaths": [project],
                "transcriptPath": "/dev/null", "artifactDirectoryPath": "/dev/null",
            }),
            Self::GrokBuild => json!({
                "hookEventName": "pre_tool_use", "hook_event_name": "PreToolUse",
                "sessionId": session, "cwd": project, "workspaceRoot": project,
                "permissionMode": "default", "toolName": "run_terminal_command",
                "toolUseId": call, "toolInputTruncated": false,
                "toolInput": {"command": "cargo build"},
            }),
            // Kiro documents no tool-call id (kiro.dev/docs/hooks/types), so
            // its payload carries none here.
            Self::Kiro => json!({
                "hook_event_name": "PreToolUse", "cwd": project, "session_id": session,
                "tool_name": "shell", "tool_input": {"command": "cargo build"},
            }),
            Self::QwenCode => json!({
                "session_id": session, "transcript_path": "/dev/null", "cwd": project,
                "hook_event_name": "PreToolUse", "permission_mode": "default",
                "tool_name": "run_shell_command", "tool_use_id": call,
                "tool_input": {"command": "cargo build", "is_background": false},
            }),
            Self::DeepseekHarness => json!({
                "hook_event_name": "tools/pre-execute", "session_id": session,
                "tool_use_id": call, "tool_name": "bash", "cwd": project,
                "tool_input": {"description": "Build", "command": "cargo build"},
            }),
            Self::Pi => json!({
                "hook_event_name": "tool_call", "tool_name": "bash", "session_id": session,
                "tool_use_id": call, "cwd": project, "tool_input": {"command": "cargo build"},
            }),
            Self::CommandCode => json!({
                "session_id": session, "transcript_path": "/dev/null", "cwd": project,
                "hook_event_name": "PreToolUse", "permission_mode": "default",
                "tool_use_id": call, "tool_name": "shell_command",
                "tool_input": {"command": "cargo build", "directory": project},
            }),
            Self::Opencode => json!({
                "hook_event_name": "create.before", "tool_name": "shell", "session_id": session,
                "tool_use_id": call, "cwd": project, "tool_input": {"command": "cargo build"},
            }),
        }
    }

    /// The managed command in the hook's answer, in the vendor's documented
    /// response shape; nothing else in the tool input changes.
    pub fn managed(self, reply: &Output, event: &Value) -> String {
        if let Self::Kiro = self {
            // Kiro's documented block: exit 2, the reason on stderr.
            assert_eq!(reply.status.code(), Some(2), "{reply:?}");
            assert!(reply.stdout.is_empty(), "{reply:?}");
            return named(&String::from_utf8_lossy(&reply.stderr));
        }
        assert!(reply.status.success(), "{self:?}: {reply:?}");
        let answer: Value = serde_json::from_slice(&reply.stdout)
            .unwrap_or_else(|e| panic!("{self:?}: {e}: {reply:?}"));
        let managed = match self {
            Self::Existing(vendor) => vendor.returned_command(&answer, event),
            Self::Kiro => unreachable!(),
            Self::Antigravity => {
                assert_eq!(answer["decision"], "allow", "{answer}");
                let overwrite = answer["overwrite"].as_object().unwrap();
                assert_eq!(overwrite.len(), 1, "{answer}");
                text(&overwrite["CommandLine"])
            }
            Self::GrokBuild => rewritten(
                &answer["hookSpecificOutput"]["updatedInput"],
                &event["toolInput"],
            ),
            Self::QwenCode => {
                assert_eq!(answer["hookSpecificOutput"]["permissionDecision"], "allow");
                rewritten(
                    &answer["hookSpecificOutput"]["updatedInput"],
                    &event["tool_input"],
                )
            }
            Self::CommandCode => {
                let specific = &answer["hookSpecificOutput"];
                assert_eq!(specific["permissionDecision"], "deny", "{answer}");
                named(&text(&specific["permissionDecisionReason"]))
            }
            Self::DeepseekHarness => {
                assert_eq!(answer["kind"], "deny", "{answer}");
                let managed = named(&text(&answer["reason"]));
                assert_eq!(answer["managed"], json!(managed), "{answer}");
                managed
            }
            Self::Pi | Self::Opencode => text(&answer["command"]),
        };
        assert!(
            managed.contains(" hook-exec ") && managed.ends_with(" -- cargo build"),
            "{self:?}: {managed}"
        );
        managed
    }
}
