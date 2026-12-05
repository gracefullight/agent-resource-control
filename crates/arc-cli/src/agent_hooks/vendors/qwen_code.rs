//! Qwen Code adapter (Lane A): a PreToolUse command hook that rewrites a
//! governed `run_shell_command` call through `hookSpecificOutput.updatedInput`.
//!
//! Official documentation, read 2026-11-27 (QwenLM/qwen-code, branch main):
//! - Hooks, `docs/users/features/hooks.md`
//!   (qwenlm.github.io/qwen-code-docs/en/users/features/hooks/):
//!   - Hooks live under `hooks.<Event>[]` entries with a `matcher` and a
//!     `hooks` array of `{"type": "command", "command": ...}` handlers. A
//!     matcher "is first compared exactly", and the shell tool's runtime id
//!     is `run_shell_command` (Claude Code's `Bash` is an accepted alias).
//!   - PreToolUse input: the common `session_id`, `cwd`, `hook_event_name`,
//!     `permission_mode` fields, plus `tool_name`, `tool_input` and
//!     `tool_use_id` ("unique identifier for this tool use instance").
//!   - Output: `hookSpecificOutput` "must include `hookEventName`", with
//!     `permissionDecision` and `permissionDecisionReason` "(REQUIRED)".
//!     `"allow"`: "let the call continue; the usual permission checks and
//!     approval prompt still apply", and "`"allow"` does not let a
//!     replacement skip any of these". `updatedInput` "replaces the tool's
//!     entire input. It is not merged with the original", so ARC returns
//!     every original field with only `command` changed.
//!   - Exit 0: "A JSON object in `stdout` controls behavior"; any other
//!     status except 2 is a "Non-blocking error ... execution continues".
//!     ARC's pass-through (switch OFF, daemon unreachable, an ungoverned
//!     call) is exit 0 with no output, so the call runs as submitted.
//!   - Project hooks are approved by the user before they run
//!     (`~/.qwen/hookApprovals.json`); ARC never writes that file.
//! - Settings, `docs/users/configuration/settings.md`: user settings file
//!   `~/.qwen/settings.json`; project settings file `.qwen/settings.json`
//!   "within your project's root directory".
//! - Shell tool, `docs/developers/tools/shell.md`: `run_shell_command`
//!   takes `command` (required), `description`, `directory` and
//!   `is_background`; ARC keeps every field but `command` byte for byte.
#[path = "qwen_code/lane_a.rs"]
pub(super) mod lane_a;
#[cfg(test)]
#[path = "qwen_code/tests.rs"]
mod tests;

#[cfg(test)]
use super::super::super::VerifiedSurface;
use super::super::super::{json_hooks::JsonHookSpec, HookContext, InstallAction, Scope, Vendor};
use super::super::{
    hook_scan::{self, HookScan},
    DocumentedScope, InstallError, NoticeFacts, NoticeRequest, VendorAdapter,
};
use arc_ipc::plugins::VendorId;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) struct Adapter;

const SCOPES: &[DocumentedScope] = &[
    DocumentedScope {
        workspace: false,
        paths: &["~/.qwen/settings.json"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.qwen/settings.json"],
    },
];

/// The shell tool's runtime id, and the alias the docs accept for it.
pub(super) const TOOL: &str = "run_shell_command";
const TOOLS: &[&str] = &[TOOL, "Bash"];
const COMMAND: &str = "/hookSpecificOutput/updatedInput/command";
const REASON: &str = "ARC runs this build or test command under its local resource governor.";
/// The adapter's domain tag in event keys and session digests.
const TAG: &str = "qwen-code";

fn entry(command: &str) -> Value {
    json!({
        "matcher": TOOL,
        "hooks": [{"type": "command", "command": command}],
    })
}

pub(super) const SPEC: JsonHookSpec = JsonHookSpec {
    id: "qwen-code",
    command_suffix: " hooks run qwen-code # ARC Qwen Code hook",
    marker: "# ARC Qwen Code hook id=",
    entries_path: &["hooks", "PreToolUse"],
    entry,
};

fn settings(scope: Scope, workspace: Option<&Path>) -> Result<PathBuf, InstallError> {
    lane_a::settings_path(
        scope,
        workspace,
        || Ok(lane_a::home()?.join(".qwen/settings.json")),
        ".qwen/settings.json",
    )
}

fn handle(
    event: &Value,
    context: &HookContext,
    surface: Option<&super::super::super::VerifiedSurface>,
) -> Option<Value> {
    if lane_a::disabled("ARC_HOOKS_QWEN_CODE_DISABLED")
        || event.get("hook_event_name")?.as_str()? != "PreToolUse"
        || event.get("tool_name")?.as_str()? != TOOL
        || !Path::new(event.get("cwd")?.as_str()?).is_absolute()
    {
        return None;
    }
    let input = event.get("tool_input")?.as_object()?;
    let command = input.get("command")?.as_str()?;
    let field = |name: &str| event.get(name)?.as_str().filter(|value| !value.is_empty());
    let identity = lane_a::identity(field("session_id"), field("tool_use_id").map(str::to_owned));
    let managed = lane_a::managed(TAG, &identity, command, context, surface)?;
    let mut updated = input.clone();
    updated.insert("command".into(), Value::String(managed));
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "permissionDecisionReason": REASON,
            "updatedInput": updated,
        }
    }))
}

impl VendorAdapter for Adapter {
    fn id(&self) -> VendorId {
        VendorId::QwenCode
    }
    fn documented_scopes(&self) -> &'static [DocumentedScope] {
        SCOPES
    }
    fn settings_path(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, InstallError> {
        settings(scope, workspace)
    }
    fn notice(&self, request: &NoticeRequest<'_>) -> Result<NoticeFacts, InstallError> {
        Ok(lane_a::notice(
            &SPEC,
            settings(request.scope, request.workspace)?,
            "Qwen Code settings",
            request,
            "the JSON event Qwen Code sends for each PreToolUse run_shell_command call (session id, tool use id, working directory, command and tool input).",
            "the command of a recognised build or test run_shell_command call, rewritten to run through arcctl hook-exec under the local ARC daemon and allowed with Qwen Code's usual permission checks and approval prompt; every other tool call passes unchanged.",
        ))
    }
    fn configure(
        &self,
        action: InstallAction,
        scope: Scope,
        workspace: Option<&Path>,
        context: &HookContext,
    ) -> Result<(), InstallError> {
        let path = settings(scope, workspace)?;
        lane_a::configure(
            Vendor::QwenCode,
            &SPEC,
            action,
            scope,
            workspace,
            &path,
            context,
        )
    }
    fn handle(&self, event: &Value, context: &HookContext) -> Option<Value> {
        handle(event, context, Some(&super::super::super::VerifiedSurface))
    }
    #[cfg(test)]
    fn handle_verified(
        &self,
        event: &Value,
        context: &HookContext,
        surface: Option<&VerifiedSurface>,
    ) -> Option<Value> {
        handle(event, context, surface)
    }
    fn wire_response(&self, raw: &[u8], response: &Value) -> Option<Vec<u8>> {
        let command = response.pointer(COMMAND)?.as_str()?;
        let input = lane_a::restored_input(raw, "tool_input", command)?;
        serde_json::to_vec(&lane_a::Specific {
            specific: lane_a::SpecificInput {
                event: "PreToolUse",
                decision: Some("allow"),
                reason: Some(REASON),
                input,
            },
        })
        .ok()
    }
    fn identity_tag(&self) -> &'static str {
        TAG
    }
    fn rewritten_command_pointer(&self) -> Option<&'static str> {
        Some(COMMAND)
    }
    fn hook_settings(&self, scope: Scope, workspace: Option<&Path>) -> Option<PathBuf> {
        settings(scope, workspace).ok()
    }
    fn hook_vocabulary(&self) -> (&'static str, &'static str) {
        ("PreToolUse", TOOL)
    }
    fn scan_hook(&self, settings: &Path) -> HookScan {
        lane_a::scan(&SPEC, settings, TOOLS)
    }
    fn probe_event(&self, cwd: &Path, session: &str, tool: &str) -> Option<Value> {
        let cwd = cwd.to_string_lossy();
        Some(json!({
            "session_id": session,
            "cwd": cwd,
            "hook_event_name": "PreToolUse",
            "permission_mode": "default",
            "tool_name": TOOL,
            "tool_use_id": tool,
            "tool_input": {"command": hook_scan::PROBE_COMMAND, "description": "ARC health probe"},
        }))
    }
}
