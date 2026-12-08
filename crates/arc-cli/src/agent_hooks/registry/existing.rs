//! The three adapters ARC shipped before the registry, registered through
//! thin wrappers. Every method delegates to the unchanged `claude`, `codex`
//! and `cursor` modules or restates the shared code's former per-vendor arm
//! verbatim; no behaviour changes.
#[cfg(test)]
use super::super::VerifiedSurface;
use super::{
    super::{claude, codex, cursor, event, HookContext, InstallAction, Scope},
    existing_notice, hook_scan, DocumentedScope, HookScan, InstallError, NoticeFacts,
    NoticeRequest, VendorAdapter,
};
use arc_ipc::plugins::VendorId;
use serde_json::{json, value::RawValue, Value};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

pub(crate) struct ClaudeCode;
pub(crate) struct Codex;
pub(crate) struct Cursor;

const CLAUDE_SCOPES: &[DocumentedScope] = &[
    DocumentedScope {
        workspace: false,
        paths: &["~/.claude/settings.json"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.claude/settings.json"],
    },
];
const CODEX_SCOPES: &[DocumentedScope] = &[
    DocumentedScope {
        workspace: false,
        paths: &["~/.codex/hooks.json"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.codex/hooks.json"],
    },
];
const CURSOR_SCOPES: &[DocumentedScope] = &[
    DocumentedScope {
        workspace: false,
        paths: &["~/.cursor/hooks.json"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.cursor/hooks.json"],
    },
];

/// Claude Code and Codex document `hookSpecificOutput.updatedInput`.
const SPECIFIC_COMMAND: &str = "/hookSpecificOutput/updatedInput/command";

/// The response shapes; the raw tool input keeps every original lexeme.
#[derive(serde::Serialize)]
struct Specific {
    #[serde(rename = "hookSpecificOutput")]
    specific: SpecificInput,
}

#[derive(serde::Serialize)]
struct SpecificInput {
    #[serde(rename = "hookEventName")]
    event: &'static str,
    #[serde(rename = "permissionDecision", skip_serializing_if = "Option::is_none")]
    decision: Option<&'static str>,
    #[serde(rename = "updatedInput")]
    input: Box<RawValue>,
}

#[derive(serde::Serialize)]
struct CursorOutput {
    updated_input: Box<RawValue>,
}

fn installed_path(settings: Result<PathBuf, &'static str>) -> Option<PathBuf> {
    settings.ok().filter(|path| path.is_absolute())
}

/// A handler group whose single command handler is ARC's.
fn handler(entry: &Value) -> Option<String> {
    entry["hooks"]
        .as_array()
        .filter(|handlers| handlers.len() == 1)
        .and_then(|handlers| handlers[0]["command"].as_str())
        .map(str::to_owned)
}

fn marked(entry: &Value, marker: &str) -> bool {
    entry["matcher"] == "Bash" && handler(entry).is_some_and(|command| command.contains(marker))
}

impl VendorAdapter for ClaudeCode {
    fn id(&self) -> VendorId {
        VendorId::ClaudeCode
    }
    fn alias(&self) -> Option<&'static str> {
        Some("claude")
    }
    fn spelling(&self) -> &'static str {
        "claude"
    }
    fn documented_scopes(&self) -> &'static [DocumentedScope] {
        CLAUDE_SCOPES
    }
    fn settings_path(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, InstallError> {
        Ok(claude::installer::settings_path(scope, workspace)?)
    }
    fn notice(&self, request: &NoticeRequest<'_>) -> Result<NoticeFacts, InstallError> {
        Ok(existing_notice::claude(request)?)
    }
    fn configure(
        &self,
        action: InstallAction,
        scope: Scope,
        workspace: Option<&Path>,
        context: &HookContext,
    ) -> Result<(), InstallError> {
        Ok(claude::configure(action, scope, workspace, context)?)
    }
    fn observe(&self, event: &Value) {
        claude::observe(event);
    }
    fn handle(&self, event: &Value, context: &HookContext) -> Option<Value> {
        claude::handle(event, context)
    }
    #[cfg(test)]
    fn handle_verified(
        &self,
        event: &Value,
        context: &HookContext,
        surface: Option<&VerifiedSurface>,
    ) -> Option<Value> {
        claude::handle_verified(event, context, surface)
    }
    fn wire_response(&self, raw: &[u8], response: &Value) -> Option<Vec<u8>> {
        let input = event::restored_input(raw, response.pointer(SPECIFIC_COMMAND)?.as_str()?)?;
        serde_json::to_vec(&Specific {
            specific: SpecificInput {
                event: "PreToolUse",
                decision: None,
                input,
            },
        })
        .ok()
    }
    fn identity_tag(&self) -> &'static str {
        super::super::event_key::CLAUDE
    }
    fn rewritten_command_pointer(&self) -> Option<&'static str> {
        Some(SPECIFIC_COMMAND)
    }
    fn hook_settings(&self, scope: Scope, workspace: Option<&Path>) -> Option<PathBuf> {
        installed_path(claude::installer::settings_path(scope, workspace))
    }
    fn scan_hook(&self, settings: &Path) -> HookScan {
        hook_scan::scan(settings, self.hook_vocabulary(), |resolved| {
            let path = claude::installer::identity::identity_path(resolved);
            let known = hook_scan::read(&path)
                .ok()
                .and_then(|bytes| claude::installer::identity::read_identity(bytes.as_deref()).ok())
                .flatten()
                .map(|identity| identity.commands)
                .unwrap_or_default();
            move |entry: &Value| {
                (claude::installer::owned_group(entry, &known, "PreToolUse")
                    || (known.is_empty() && marked(entry, claude::installer::MARKER)))
                .then(|| handler(entry))
                .flatten()
            }
        })
    }
    fn probe_event(&self, cwd: &Path, session: &str, tool: &str) -> Option<Value> {
        let cwd = cwd.to_string_lossy();
        Some(json!({
            "session_id": session,
            "cwd": cwd,
            "permission_mode": "default",
            "hook_event_name": "PreToolUse",
            "tool_name": "Bash",
            "tool_use_id": tool,
            "tool_input": {"command": hook_scan::PROBE_COMMAND, "description": "ARC health probe"},
        }))
    }
}

impl VendorAdapter for Codex {
    fn id(&self) -> VendorId {
        VendorId::Codex
    }
    fn documented_scopes(&self) -> &'static [DocumentedScope] {
        CODEX_SCOPES
    }
    fn settings_path(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, InstallError> {
        Ok(codex::installer::settings_path(scope, workspace)?)
    }
    fn notice(&self, request: &NoticeRequest<'_>) -> Result<NoticeFacts, InstallError> {
        Ok(existing_notice::codex(request)?)
    }
    fn configure(
        &self,
        action: InstallAction,
        scope: Scope,
        workspace: Option<&Path>,
        context: &HookContext,
    ) -> Result<(), InstallError> {
        Ok(codex::configure(action, scope, workspace, context)?)
    }
    fn handle(&self, event: &Value, context: &HookContext) -> Option<Value> {
        codex::handle(event, context)
    }
    #[cfg(test)]
    fn handle_verified(
        &self,
        event: &Value,
        context: &HookContext,
        surface: Option<&VerifiedSurface>,
    ) -> Option<Value> {
        codex::handle_verified(event, context, surface)
    }
    fn wire_response(&self, raw: &[u8], response: &Value) -> Option<Vec<u8>> {
        let input = event::restored_input(raw, response.pointer(SPECIFIC_COMMAND)?.as_str()?)?;
        serde_json::to_vec(&Specific {
            specific: SpecificInput {
                event: "PreToolUse",
                decision: Some("allow"),
                input,
            },
        })
        .ok()
    }
    fn identity_tag(&self) -> &'static str {
        super::super::event_key::CODEX
    }
    fn usage_capability(&self) -> Option<&'static str> {
        Some(arc_ipc::meter::usage::CODEX_ADVERTISEMENT)
    }
    fn rewritten_command_pointer(&self) -> Option<&'static str> {
        Some(SPECIFIC_COMMAND)
    }
    fn hook_settings(&self, scope: Scope, workspace: Option<&Path>) -> Option<PathBuf> {
        installed_path(codex::installer::settings_path(scope, workspace))
    }
    fn scan_hook(&self, settings: &Path) -> HookScan {
        hook_scan::scan(settings, self.hook_vocabulary(), |resolved| {
            let path = codex::installer::identity_path(resolved);
            let known = hook_scan::read(&path)
                .ok()
                .and_then(|bytes| codex::installer::read_identity(bytes.as_deref()).ok())
                .flatten()
                .map(|identity| identity.commands)
                .unwrap_or_default();
            move |entry: &Value| {
                (codex::installer::owned_group(entry, &known)
                    || (known.is_empty() && marked(entry, codex::installer::MARKER)))
                .then(|| handler(entry))
                .flatten()
            }
        })
    }
    fn probe_event(&self, cwd: &Path, session: &str, tool: &str) -> Option<Value> {
        let cwd = cwd.to_string_lossy();
        Some(json!({
            "session_id": session,
            "turn_id": tool,
            "tool_use_id": tool,
            "cwd": cwd,
            "hook_event_name": "PreToolUse",
            "permission_mode": "default",
            "tool_name": "Bash",
            "tool_input": {"command": hook_scan::PROBE_COMMAND, "workdir": cwd},
        }))
    }
}

impl VendorAdapter for Cursor {
    fn id(&self) -> VendorId {
        VendorId::Cursor
    }
    fn documented_scopes(&self) -> &'static [DocumentedScope] {
        CURSOR_SCOPES
    }
    fn settings_path(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, InstallError> {
        Ok(cursor::installer::settings_path(scope, workspace)?)
    }
    fn notice(&self, request: &NoticeRequest<'_>) -> Result<NoticeFacts, InstallError> {
        Ok(existing_notice::cursor(request)?)
    }
    fn configure(
        &self,
        action: InstallAction,
        scope: Scope,
        workspace: Option<&Path>,
        context: &HookContext,
    ) -> Result<(), InstallError> {
        Ok(cursor::configure(action, scope, workspace, context)?)
    }
    fn handle(&self, event: &Value, context: &HookContext) -> Option<Value> {
        cursor::handle(event, context)
    }
    #[cfg(test)]
    fn handle_verified(
        &self,
        event: &Value,
        context: &HookContext,
        surface: Option<&VerifiedSurface>,
    ) -> Option<Value> {
        cursor::handle_verified(event, context, surface)
    }
    fn wire_response(&self, raw: &[u8], response: &Value) -> Option<Vec<u8>> {
        let command = response.pointer("/updated_input/command")?.as_str()?;
        let updated_input = event::restored_input(raw, command)?;
        serde_json::to_vec(&CursorOutput { updated_input }).ok()
    }
    /// Cursor documents nonzero, other than 2, as fail-open. Its permission
    /// hook blocks invalid or schema-invalid JSON.
    fn no_answer_exit(&self) -> ExitCode {
        ExitCode::FAILURE
    }
    /// Cursor's Guard answers a paused Governor with its documented allow and
    /// starts nothing (ADR-006 D2), so the gate does not replace it.
    fn governor_off_exit(&self) -> Option<ExitCode> {
        None
    }
    fn identity_tag(&self) -> &'static str {
        super::super::event_key::CURSOR
    }
    fn rewritten_command_pointer(&self) -> Option<&'static str> {
        Some("/updated_input/command")
    }
    fn hook_settings(&self, scope: Scope, workspace: Option<&Path>) -> Option<PathBuf> {
        let path = match (scope, workspace) {
            (Scope::Workspace, Some(dir)) => dir.join(".cursor"),
            (Scope::Workspace, None) => return None,
            (Scope::User, _) => PathBuf::from(std::env::var_os("HOME")?).join(".cursor"),
        }
        .join("hooks.json");
        path.is_absolute().then_some(path)
    }
    fn hook_vocabulary(&self) -> (&'static str, &'static str) {
        ("preToolUse", "Shell")
    }
    fn scan_hook(&self, settings: &Path) -> HookScan {
        let scan = hook_scan::scan(settings, self.hook_vocabulary(), |_| {
            |entry: &Value| {
                cursor::installer::owned_entry(entry)
                    .then(|| entry["command"].as_str().map(str::to_owned))
                    .flatten()
            }
        });
        if scan != HookScan::NotInstalled {
            return scan;
        }
        // The Guard grade's entry is under beforeShellExecution.
        std::fs::read(settings)
            .ok()
            .and_then(|bytes| cursor::guard_install::installed(&bytes))
            .map_or(HookScan::NotInstalled, |(position, command)| {
                HookScan::Installed {
                    position,
                    command,
                    overriding: Vec::new(),
                    guard: true,
                }
            })
    }
    fn probe_event(&self, cwd: &Path, session: &str, tool: &str) -> Option<Value> {
        let cwd = cwd.to_string_lossy();
        Some(json!({
            "conversation_id": session,
            "generation_id": tool,
            "hook_event_name": "preToolUse",
            "tool_name": "Shell",
            "tool_use_id": tool,
            "cwd": cwd,
            "workspace_roots": [cwd],
            "tool_input": {"command": hook_scan::PROBE_COMMAND, "working_directory": cwd},
        }))
    }
}
