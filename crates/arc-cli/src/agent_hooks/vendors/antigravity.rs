//! Antigravity adapter (Lane A): ARC's own named hook in `hooks.json`, whose
//! PreToolUse command handler rewrites a governed `run_command` call through
//! the documented `overwrite` (a shallow merge into `toolCall.args`).
//!
//! Official documentation, antigravity.google/docs/hooks, read 2026-11-27
//! (the App, CLI and IDE sections share one schema):
//! - Locations: workspace `hooks.json` under `.agents/` at the project root
//!   (the closing.md fact table's `<p>/.agents/hooks.json`) and global
//!   `~/.gemini/config/hooks.json`.
//! - Format: "The hooks.json file maps hook names to their event
//!   configurations"; each named hook holds `PreToolUse: [{"matcher":
//!   "run_command", "hooks": [{"type": "command", "command": ...}]}]` and an
//!   optional `enabled`. ARC owns exactly one name, `arc-hook`, and removes
//!   it on uninstall once it holds no entry.
//! - Shell tool: `run_command`, "Propose a Bash command to run", with
//!   arguments `CommandLine`, `Cwd`, `WaitMsBeforeAsync`, `RunPersistent`
//!   and `RequestedTerminalID`.
//! - PreToolUse input (camelCase): `toolCall.name`, `toolCall.args`,
//!   `stepIdx` ("The 0-based index of the current step in the trajectory")
//!   and the common `conversationId`, `workspacePaths`, `transcriptPath`,
//!   `artifactDirectoryPath`, `modelName`, `lastUserInput`. PostToolUse
//!   input adds `error`, which a PreToolUse event never carries.
//! - PreToolUse output: `decision` (required) `"allow"`: "Allows the tool
//!   call to proceed, delegating to the next hook or default policy", so
//!   the user's permission policy decides as before; `overwrite`:
//!   "Replacement arguments merged (shallow top-level merge) into
//!   toolCall.args before execution", so ARC sends only `CommandLine`.
//!
//! Not documented, and therefore ARC's own choices: the docs name no tool
//! call id, so the event tuple's tool call is `stepIdx` with the call's
//! `Cwd` and `CommandLine`, which one redelivered call repeats and two
//! different calls of one step do not share. They state no exit-status or
//! empty-output semantics; ARC's pass-through is exit 0 with no output, as
//! for Claude Code. They document no order across named hooks, so the
//! override scan reports only later entries inside ARC's own hook.
#[cfg(test)]
#[path = "antigravity/tests.rs"]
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
        paths: &["~/.gemini/config/hooks.json"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.agents/hooks.json"],
    },
];

pub(super) const TOOL: &str = "run_command";
/// ARC's named hook in the vendor's `hooks.json`.
pub(super) const NAME: &str = "arc-hook";
const COMMAND: &str = "/overwrite/CommandLine";
const TAG: &str = "antigravity";

fn entry(command: &str) -> Value {
    json!({
        "matcher": TOOL,
        "hooks": [{"type": "command", "command": command}],
    })
}

pub(super) const SPEC: JsonHookSpec = JsonHookSpec {
    id: "antigravity",
    command_suffix: " hooks run antigravity # ARC Antigravity hook",
    marker: "# ARC Antigravity hook id=",
    entries_path: &[NAME, "PreToolUse"],
    entry,
};

fn settings(scope: Scope, workspace: Option<&Path>) -> Result<PathBuf, InstallError> {
    lane_a::settings_path(
        scope,
        workspace,
        || Ok(lane_a::home()?.join(".gemini/config/hooks.json")),
        ".agents/hooks.json",
    )
}

/// The tool call of the event tuple: the step and the call's own arguments.
fn tool_call(event: &Value, cwd: &str, command: &str) -> Option<String> {
    let step = event.get("stepIdx")?.as_u64()?;
    Some(format!("{step}\0{cwd}\0{command}"))
}

fn handle(
    event: &Value,
    context: &HookContext,
    surface: Option<&super::super::super::VerifiedSurface>,
) -> Option<Value> {
    let call = event.get("toolCall")?;
    if lane_a::disabled("ARC_HOOKS_ANTIGRAVITY_DISABLED")
        || event.get("error").is_some()
        || call.get("name")?.as_str()? != TOOL
    {
        return None;
    }
    let args = call.get("args")?.as_object()?;
    let cwd = args.get("Cwd")?.as_str()?;
    if !Path::new(cwd).is_absolute() {
        return None;
    }
    let command = args.get("CommandLine")?.as_str()?;
    let session = event
        .get("conversationId")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
    let identity = lane_a::identity(session, tool_call(event, cwd, command));
    let managed = lane_a::managed(TAG, &identity, command, context, surface)?;
    Some(json!({"decision": "allow", "overwrite": {"CommandLine": managed}}))
}

impl VendorAdapter for Adapter {
    fn id(&self) -> VendorId {
        VendorId::Antigravity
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
            "Antigravity hooks, ARC's arc-hook entry only",
            request,
            "the JSON event Antigravity sends for each PreToolUse run_command call (conversation id, step index, command line, working directory and the other arguments).",
            "the CommandLine of a recognised build or test run_command call, overwritten to run through arcctl hook-exec under the local ARC daemon; the decision is allow, so Antigravity's own permission policy still decides, and every other tool call passes unchanged.",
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
            Vendor::Antigravity,
            &SPEC,
            action,
            scope,
            workspace,
            &path,
            context,
        )?;
        if matches!(action, InstallAction::Uninstall) {
            lane_a::prune(&SPEC, &path, NAME, &json!({"PreToolUse": []}))?;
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
    /// The overwrite names only `CommandLine`; the shallow merge keeps every
    /// other argument exactly as Antigravity sent it.
    fn wire_response(&self, _raw: &[u8], response: &Value) -> Option<Vec<u8>> {
        let command = response.pointer(COMMAND)?.as_str()?;
        serde_json::to_vec(&json!({"decision": "allow", "overwrite": {"CommandLine": command}}))
            .ok()
    }
    fn identity_tag(&self) -> &'static str {
        TAG
    }
    fn session_id<'a>(&self, event: &'a Value) -> Option<&'a str> {
        event
            .get("conversationId")?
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
        lane_a::scan(&SPEC, settings, &[TOOL])
    }
    fn probe_event(&self, cwd: &Path, session: &str, tool: &str) -> Option<Value> {
        let cwd = cwd.to_string_lossy();
        // The probe's fresh random id stands in as the step's numeric index.
        let step = u64::from_str_radix(tool.get(..12)?, 16).ok()?;
        Some(json!({
            "toolCall": {
                "name": TOOL,
                "args": {"CommandLine": hook_scan::PROBE_COMMAND, "Cwd": cwd, "WaitMsBeforeAsync": 0},
            },
            "stepIdx": step,
            "conversationId": session,
            "workspacePaths": [cwd],
        }))
    }
}
