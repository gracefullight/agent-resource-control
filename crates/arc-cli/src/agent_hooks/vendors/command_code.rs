//! Command Code adapter (Lane B): Guard on the documented PreToolUse deny,
//! plus the Managed Launcher (`arcctl launch command-code -- cmd ...`).
//!
//! Official documentation checked (commandcode.ai, retrieved 2026-11-27):
//! - <https://commandcode.ai/docs/hooks> and
//!   <https://commandcode.ai/docs/settings>: hooks live under a top-level
//!   `hooks` key of `~/.commandcode/settings.json` (user) or
//!   `<project>/.commandcode/settings.json` (project), keyed by event
//!   (`PreToolUse`, `PostToolUse`, `Stop`, `SessionStart`). Each event holds
//!   `{matcher?, hooks: [{type: "command", command, timeout?}]}`; an omitted
//!   matcher matches every tool, and `timeout` defaults to 30 s.
//! - The PreToolUse stdin object carries `session_id`, `transcript_path`,
//!   `cwd`, `hook_event_name`, `permission_mode`, `tool_use_id` ("present on
//!   every real tool call"), `tool_name` (`shell_command` for the shell),
//!   `tool_display_name` (`SHELL`) and `tool_input` (`command`, `args?`,
//!   `directory?`, `timeout?`).
//! - Exit 0 with `hookSpecificOutput.permissionDecision: "deny"` blocks the
//!   tool and shows `permissionDecisionReason` to the model. The page
//!   documents no `updatedInput` or other input rewrite (SRS §5.3 L373).
//!
//! The matcher's subject is documented inconsistently (`shell` against the
//! display name `SHELL`), so ARC's entry has no matcher and the hook itself
//! answers only `shell_command`/`SHELL` calls; every other call exits 0 with
//! no output (Command Code's default allow). The entry is installed through
//! the shared JSON hook-settings installer (`json_hooks`), which changes only
//! ARC's own entry.
use super::{
    super::{
        super::{install_notice, json_hooks, HookContext, InstallAction, Scope},
        hook_scan::{self, HookScan, PROBE_COMMAND},
        DocumentedScope, InstallError, NoticeFacts, NoticeRequest, Vendor, VendorAdapter,
    },
    kiro::guard,
};
use arc_ipc::plugins::VendorId;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) struct Adapter;

const SCOPES: &[DocumentedScope] = &[
    DocumentedScope {
        workspace: false,
        paths: &["~/.commandcode/settings.json"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.commandcode/settings.json"],
    },
];

pub(crate) const SPEC: json_hooks::JsonHookSpec = json_hooks::JsonHookSpec {
    id: "command-code",
    command_suffix: " hooks run command-code # ARC Command Code hook",
    marker: "# ARC Command Code hook id=",
    entries_path: &["hooks", "PreToolUse"],
    entry,
};

/// Command Code's documented HookDefinition with ARC's one command. The
/// documented default timeout (30 s) applies: the shared installer masks
/// number lexemes while it edits, so ARC's entry carries no number.
fn entry(command: &str) -> Value {
    json!({"hooks": [{"type": "command", "command": command}]})
}

fn settings(scope: Scope, workspace: Option<&Path>) -> Result<PathBuf, &'static str> {
    let root = match (scope, workspace) {
        (Scope::Workspace, Some(dir)) => dir.to_path_buf(),
        (Scope::Workspace, None) => return Err("A workspace scope requires --workspace."),
        (Scope::User, _) => std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .ok_or("HOME must be an absolute directory for a Command Code user-scope hook.")?,
    };
    Ok(root.join(".commandcode/settings.json"))
}

/// Command Code's documented PreToolUse denial.
pub(crate) fn denial(reason: &str) -> Value {
    json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": reason,
    }})
}

fn shell_call(event: &Value) -> Option<&str> {
    let shell = event.get("tool_name").and_then(Value::as_str) == Some("shell_command")
        || event.get("tool_display_name").and_then(Value::as_str) == Some("SHELL");
    let input = event.get("tool_input")?;
    // Separate `args` cannot be named as one exact argv here: allow.
    let args = input
        .get("args")
        .is_some_and(|args| !args.is_null() && args.as_array().is_none_or(|a| !a.is_empty()));
    (shell && !args).then(|| input.get("command")?.as_str())?
}

impl VendorAdapter for Adapter {
    fn id(&self) -> VendorId {
        VendorId::CommandCode
    }
    fn documented_scopes(&self) -> &'static [DocumentedScope] {
        SCOPES
    }
    fn settings_path(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, InstallError> {
        Ok(settings(scope, workspace)?)
    }
    fn notice(&self, request: &NoticeRequest<'_>) -> Result<NoticeFacts, InstallError> {
        let path = install_notice::resolved(settings(request.scope, request.workspace)?);
        let identity = json_hooks::identity_path(&SPEC, &path);
        let id = install_notice::recorded_id(&identity, |bytes| {
            json_hooks::read_identity(&SPEC, Some(bytes))
                .ok()
                .flatten()
                .map(|identity| identity.id)
        });
        Ok(NoticeFacts {
            files: vec![
                (path.clone(), "Command Code settings"),
                (identity, "ARC identity sidecar"),
                (
                    install_notice::sibling(&path, ".arc-command-code-lock"),
                    "ARC lock sidecar, kept",
                ),
                (
                    path.with_file_name(".arc-command-code-<random>.tmp"),
                    "temporary, removed before exit",
                ),
            ],
            command: json_hooks::hook_command(&SPEC, request.executable, &id),
            also: None,
            see: "the JSON event Command Code sends for each tool call (session id, tool call id, working directory, tool name and tool input).",
            change: "nothing: Command Code documents no input rewrite, so every tool call keeps its input.",
            block: Some("a recognised local build, test, lint, typecheck, dev-server or watch shell command while the ARC daemon governs it; the denial names the exact managed command to run instead. Full coverage: arcctl launch command-code -- cmd"),
        })
    }
    fn configure(
        &self,
        action: InstallAction,
        scope: Scope,
        workspace: Option<&Path>,
        context: &HookContext,
    ) -> Result<(), InstallError> {
        json_hooks::configure(&SPEC, action, &settings(scope, workspace)?, context)?;
        if matches!(action, InstallAction::Install) {
            install_notice::installed(Vendor::CommandCode, scope, workspace);
        }
        Ok(())
    }
    fn handle(&self, event: &Value, context: &HookContext) -> Option<Value> {
        if event.get("hook_event_name")?.as_str()? != "PreToolUse" {
            return None;
        }
        let command = shell_call(event)?;
        guard::decide(
            event,
            command,
            self.identity_tag(),
            "ARC_HOOKS_COMMAND_CODE_DISABLED",
            context,
        )
    }
    fn wire_response(&self, raw: &[u8], response: &Value) -> Option<Vec<u8>> {
        if guard::probe(raw) {
            return serde_json::to_vec(response).ok();
        }
        serde_json::to_vec(&denial(&guard::reason(response)?)).ok()
    }
    fn rewritten_command_pointer(&self) -> Option<&'static str> {
        Some(guard::MANAGED)
    }
    fn hook_settings(&self, scope: Scope, workspace: Option<&Path>) -> Option<PathBuf> {
        settings(scope, workspace)
            .ok()
            .filter(|path| path.is_absolute())
    }
    fn hook_vocabulary(&self) -> (&'static str, &'static str) {
        ("PreToolUse", "shell")
    }
    fn scan_hook(&self, settings: &Path) -> HookScan {
        hook_scan::scan(settings, self.hook_vocabulary(), |resolved| {
            let known = hook_scan::read(&json_hooks::identity_path(&SPEC, resolved))
                .ok()
                .flatten()
                .and_then(|bytes| json_hooks::read_identity(&SPEC, Some(&bytes)).ok())
                .flatten()
                .map(|identity| identity.commands)
                .unwrap_or_default();
            move |entry: &Value| {
                json_hooks::owned_entry(&SPEC, entry, &known)
                    .then(|| {
                        entry
                            .pointer("/hooks/0/command")?
                            .as_str()
                            .map(str::to_owned)
                    })
                    .flatten()
            }
        })
    }
    fn probe_event(&self, cwd: &Path, session: &str, tool: &str) -> Option<Value> {
        let cwd = cwd.to_string_lossy();
        let mut event = json!({
            "session_id": session,
            "cwd": cwd,
            "hook_event_name": "PreToolUse",
            "permission_mode": "default",
            "tool_use_id": tool,
            "tool_name": "shell_command",
            "tool_display_name": "SHELL",
            "tool_input": {"command": PROBE_COMMAND, "directory": cwd},
        });
        event[guard::PROBE_FLAG] = Value::Bool(true);
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_shell_command_is_guarded() {
        let call = |input: Value| json!({"tool_name": "shell_command", "tool_input": input});
        assert_eq!(
            shell_call(&call(json!({"command": "cargo build"}))),
            Some("cargo build")
        );
        assert_eq!(
            shell_call(&call(json!({"command": "cargo build", "args": []}))),
            Some("cargo build")
        );
        assert_eq!(
            shell_call(&call(json!({"command": "cargo", "args": ["build"]}))),
            None
        );
        let display = json!({"tool_display_name": "SHELL", "tool_input": {"command": "x"}});
        assert_eq!(shell_call(&display), Some("x"));
        let read = json!({"tool_name": "read_file", "tool_input": {"command": "x"}});
        assert_eq!(shell_call(&read), None);
    }

    #[test]
    fn the_denial_is_the_documented_shape_naming_the_managed_command() {
        let response = json!({"kind": "deny", "class": "TEST", "original": "cargo test",
            "managed": "'/a' hook-exec -- cargo test"});
        let wire: Value = serde_json::from_slice(
            &Adapter
                .wire_response(br#"{"hook_event_name":"PreToolUse"}"#, &response)
                .unwrap(),
        )
        .unwrap();
        let specific = &wire["hookSpecificOutput"];
        assert_eq!(specific["hookEventName"], "PreToolUse");
        assert_eq!(specific["permissionDecision"], "deny");
        let reason = specific["permissionDecisionReason"].as_str().unwrap();
        assert!(reason.ends_with("'/a' hook-exec -- cargo test"), "{reason}");
        assert_eq!(wire.as_object().unwrap().len(), 1, "no undocumented field");
        assert_eq!(
            entry("c"),
            json!({"hooks": [{"type": "command", "command": "c"}]})
        );
    }
}
