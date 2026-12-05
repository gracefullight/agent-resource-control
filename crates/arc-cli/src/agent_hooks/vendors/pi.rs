//! Pi adapter (Lane C, Rewrite grade). Official documentation:
//!
//! - docs.pi.dev/latest/extensions: an extension "exports a default factory
//!   function that receives `ExtensionAPI`"; `~/.pi/agent/extensions/*.ts`
//!   (global) and `.pi/extensions/` (project-local, loaded only once the
//!   project is trusted) are auto-discovered; `pi.on("tool_call", async
//!   (event, ctx) => ...)` fires before a tool runs with `event.toolName`,
//!   `event.toolCallId` and "`event.input` is mutable. Mutate it in place to
//!   patch tool arguments before execution"; the bash input is `{ command:
//!   string; timeout?: number }`; `ctx.cwd` and
//!   `ctx.sessionManager.getSessionId()`.
//! - docs.pi.dev/latest/packages and docs.pi.dev/latest/cli: packaging and
//!   the `pi` executable; no settings registration is needed for a file in
//!   an auto-discovered directory, so ARC writes none.
//!
//! The install writes one ARC-owned extension (`vendors/extension.rs`). Its
//! `tool_call` handler runs `arcctl hooks run pi` with the event and replaces
//! only `event.input.command` with the managed command; every other input
//! field, the cwd and the environment stay the vendor's.
#[path = "extension.rs"]
pub(super) mod extension;

use super::super::super::{HookContext, InstallAction, Scope, Vendor};
use super::super::{
    hook_scan::HookScan, DocumentedScope, InstallError, NoticeFacts, NoticeRequest, VendorAdapter,
};
use arc_ipc::plugins::VendorId;
use extension::ExtensionSpec;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(crate) struct Adapter;

const SCOPES: &[DocumentedScope] = &[
    DocumentedScope {
        workspace: false,
        paths: &["~/.pi/agent/extensions/"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.pi/extensions/"],
    },
];

pub(crate) const SPEC: ExtensionSpec = ExtensionSpec {
    vendor: VendorId::Pi,
    file_name: "arc-pi.ts",
    user_dir: ".pi/agent/extensions",
    workspace_dir: ".pi/extensions",
    event: "tool_call",
    tool: "bash",
    body: include_str!("pi/extension.ts"),
    disabled: "ARC_HOOKS_PI_DISABLED",
};

impl VendorAdapter for Adapter {
    fn id(&self) -> VendorId {
        VendorId::Pi
    }
    fn documented_scopes(&self) -> &'static [DocumentedScope] {
        SCOPES
    }
    fn settings_path(
        &self,
        scope: Scope,
        workspace: Option<&Path>,
    ) -> Result<PathBuf, InstallError> {
        Ok(extension::path(&SPEC, scope, workspace)?)
    }
    fn notice(&self, request: &NoticeRequest<'_>) -> Result<NoticeFacts, InstallError> {
        let path = extension::path(&SPEC, request.scope, request.workspace)?;
        Ok(NoticeFacts {
            files: vec![
                (path.clone(), "ARC Pi extension, generated; nothing else in the directory changes"),
                (
                    path.with_file_name(".arc-pi-<random>.tmp"),
                    "temporary, removed before exit",
                ),
            ],
            command: extension::hook_command(&SPEC, request.executable),
            also: None,
            see: "the tool_call event Pi sends for each bash tool call: the session id, the tool call id, the working directory and the command.",
            change: "event.input.command of a recognised build or test bash call, rewritten to run through arcctl hook-exec under the local ARC daemon; every other tool call and input field passes unchanged. A project-scope extension loads only once Pi trusts the project. Full coverage of every process: arcctl launch pi -- pi.",
            block: None,
        })
    }
    fn configure(
        &self,
        action: InstallAction,
        scope: Scope,
        workspace: Option<&Path>,
        context: &HookContext,
    ) -> Result<(), InstallError> {
        extension::configure(&SPEC, action, scope, workspace, context)?;
        if matches!(action, InstallAction::Install) {
            super::super::super::install_notice::installed(Vendor::Pi, scope, workspace);
        }
        Ok(())
    }
    fn handle(&self, event: &Value, context: &HookContext) -> Option<Value> {
        extension::handle(&SPEC, event, context)
    }
    fn wire_response(&self, _raw: &[u8], response: &Value) -> Option<Vec<u8>> {
        extension::wire_response(response)
    }
    fn rewritten_command_pointer(&self) -> Option<&'static str> {
        Some("/command")
    }
    fn hook_settings(&self, scope: Scope, workspace: Option<&Path>) -> Option<PathBuf> {
        extension::path(&SPEC, scope, workspace)
            .ok()
            .filter(|path| path.is_absolute())
    }
    fn hook_vocabulary(&self) -> (&'static str, &'static str) {
        (SPEC.event, SPEC.tool)
    }
    fn scan_hook(&self, settings: &Path) -> HookScan {
        extension::scan(&SPEC, settings)
    }
    fn probe_event(&self, cwd: &Path, session: &str, tool: &str) -> Option<Value> {
        Some(extension::probe_event(&SPEC, cwd, session, tool))
    }
}
