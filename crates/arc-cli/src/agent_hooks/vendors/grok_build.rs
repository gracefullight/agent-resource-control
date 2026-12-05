//! Grok Build adapter (Lane A): one ARC-owned hook file whose PreToolUse
//! command hook rewrites a governed `run_terminal_command` call through
//! `hookSpecificOutput.updatedInput`.
//!
//! Official documentation, read 2026-11-27 (xai-org/grok-build, branch main):
//! - Hooks, `crates/codegen/xai-grok-pager/docs/user-guide/10-hooks.md`:
//!   - Locations: global `~/.grok/hooks/*.json` ("Always" trusted) and
//!     project `<project>/.grok/hooks/*.json` ("Requires trust", granted by
//!     `/hooks-trust`); all are merged. ARC writes one file of its own,
//!     `arc.json`, in either directory and never another file there.
//!   - File format: `{"hooks": {"PreToolUse": [{"matcher": ..., "hooks":
//!     [{"type": "command", "command": ..., "timeout": ...}]}]}}`; the
//!     command may be an "inline shell command"; `timeout` is in seconds
//!     (PreToolUse default 5), which ARC keeps.
//!   - The shell tool is `run_terminal_command` (`Bash` is its alias).
//!   - Input is camelCase: `sessionId`, `cwd`, `permissionMode`, `toolName`,
//!     `toolInput` and, always, `toolUseId` and `toolInputTruncated`;
//!     `hook_event_name` carries Claude's `PreToolUse`.
//!   - Rewrite: `{"hookSpecificOutput": {"hookEventName": "PreToolUse",
//!     "updatedInput": {...}}}`; "Omitting `decision` while returning
//!     `updatedInput` allows the call and applies the rewrite", and an
//!     `allow` "does not auto-approve a call the user would otherwise be
//!     asked about", so the permission prompt is unchanged. The rewritten
//!     input must pass the tool's schema, so ARC returns every original
//!     field with only `command` changed.
//!   - Exit 0 is "Success / allow"; failures and "Other" exits are
//!     fail-open. ARC's pass-through (switch OFF, daemon unreachable, an
//!     ungoverned or truncated call) is exit 0 with no output.
//! - Configuration, `.../user-guide/05-configuration.md`: `GROK_HOME`
//!   "Override config directory (default: `~/.grok`)"; ARC's user file is
//!   `$GROK_HOME/hooks/arc.json` when it is set.
//!
//! Grok also reads Claude Code's settings for compatibility. ARC's Claude
//! Code hook ignores Grok's camelCase events (it requires `tool_name`), so
//! one Grok call is never rewritten twice.
#[cfg(test)]
#[path = "grok_build/tests.rs"]
mod tests;

#[cfg(test)]
use super::super::super::VerifiedSurface;
use super::super::super::{json_hooks::JsonHookSpec, HookContext, InstallAction, Scope, Vendor};
use super::super::{
    hook_scan::{self, HookScan},
    DocumentedScope, InstallError, NoticeFacts, NoticeRequest, VendorAdapter,
};
use super::qwen_code::lane_a;
use arc_ipc::plugins::VendorId;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) struct Adapter;

const SCOPES: &[DocumentedScope] = &[
    DocumentedScope {
        workspace: false,
        paths: &["~/.grok/hooks/*.json"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.grok/hooks/*.json"],
    },
];

pub(super) const TOOL: &str = "run_terminal_command";
const TOOLS: &[&str] = &[TOOL, "Bash"];
/// ARC's own file in the vendor's hooks directory.
pub(super) const FILE: &str = "arc.json";
const COMMAND: &str = "/hookSpecificOutput/updatedInput/command";
const TAG: &str = "grok-build";

/// No `timeout`: the documented PreToolUse default (5 s) bounds the hook,
/// and the shared installer recognises only number-free entry shapes.
fn entry(command: &str) -> Value {
    json!({
        "matcher": TOOL,
        "hooks": [{"type": "command", "command": command}],
    })
}

pub(super) const SPEC: JsonHookSpec = JsonHookSpec {
    id: "grok-build",
    command_suffix: " hooks run grok-build # ARC Grok Build hook",
    marker: "# ARC Grok Build hook id=",
    entries_path: &["hooks", "PreToolUse"],
    entry,
};

fn user_file() -> Result<PathBuf, &'static str> {
    let directory = match std::env::var_os("GROK_HOME").filter(|value| !value.is_empty()) {
        Some(directory) => PathBuf::from(directory),
        None => lane_a::home()?.join(".grok"),
    };
    Ok(directory.join("hooks").join(FILE))
}

fn settings(scope: Scope, workspace: Option<&Path>) -> Result<PathBuf, InstallError> {
    lane_a::settings_path(scope, workspace, user_file, ".grok/hooks/arc.json")
}

fn handle(
    event: &Value,
    context: &HookContext,
    surface: Option<&super::super::super::VerifiedSurface>,
) -> Option<Value> {
    if lane_a::disabled("ARC_HOOKS_GROK_BUILD_DISABLED")
        || event.get("hook_event_name")?.as_str()? != "PreToolUse"
        || event.get("toolName")?.as_str()? != TOOL
        || event.get("toolInputTruncated").is_some_and(|v| v != false)
        || !Path::new(event.get("cwd")?.as_str()?).is_absolute()
    {
        return None;
    }
    let input = event.get("toolInput")?.as_object()?;
    let command = input.get("command")?.as_str()?;
    let field = |name: &str| event.get(name)?.as_str().filter(|value| !value.is_empty());
    let identity = lane_a::identity(field("sessionId"), field("toolUseId").map(str::to_owned));
    let managed = lane_a::managed(TAG, &identity, command, context, surface)?;
    let mut updated = input.clone();
    updated.insert("command".into(), Value::String(managed));
    Some(json!({
        "hookSpecificOutput": {"hookEventName": "PreToolUse", "updatedInput": updated}
    }))
}

impl VendorAdapter for Adapter {
    fn id(&self) -> VendorId {
        VendorId::GrokBuild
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
            "ARC's Grok Build hook file, removed by uninstall",
            request,
            "the JSON event Grok Build sends for each PreToolUse run_terminal_command call (session id, tool use id, working directory, command and tool input).",
            "the command of a recognised build or test run_terminal_command call, rewritten to run through arcctl hook-exec under the local ARC daemon; Grok Build's permission prompt is unchanged and every other tool call passes unchanged.",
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
            Vendor::GrokBuild,
            &SPEC,
            action,
            scope,
            workspace,
            &path,
            context,
        )?;
        if matches!(action, InstallAction::Uninstall) {
            // The file is ARC's alone: without ARC's entry it goes.
            lane_a::prune(&SPEC, &path, "hooks", &json!({"PreToolUse": []}))?;
        }
        Ok(())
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
        let input = lane_a::restored_input(raw, "toolInput", command)?;
        serde_json::to_vec(&lane_a::Specific {
            specific: lane_a::SpecificInput {
                event: "PreToolUse",
                decision: None,
                reason: None,
                input,
            },
        })
        .ok()
    }
    fn identity_tag(&self) -> &'static str {
        TAG
    }
    fn session_id<'a>(&self, event: &'a Value) -> Option<&'a str> {
        event
            .get("sessionId")?
            .as_str()
            .filter(|value| !value.is_empty())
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
            "hookEventName": "pre_tool_use",
            "hook_event_name": "PreToolUse",
            "sessionId": session,
            "cwd": cwd,
            "workspaceRoot": cwd,
            "permissionMode": "default",
            "toolName": TOOL,
            "toolUseId": tool,
            "toolInputTruncated": false,
            "toolInput": {"command": hook_scan::PROBE_COMMAND},
        }))
    }
}
