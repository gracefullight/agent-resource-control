//! OpenCode adapter (Lane C, Rewrite grade). Official documentation:
//!
//! - opencode.ai/v2/docs/build/plugins/server, "Shell hook": "Modify shell
//!   commands, working directories, timeouts, executables, or environment
//!   variables before execution", `ctx.shell.hook("create.before", (event)
//!   => ...)` with `ShellCreateBefore { command: string; cwd: string;
//!   timeout: number; shell: string; env: Record<string, string |
//!   undefined> }`, no field `readonly`; "Multiple plugins can register the
//!   same hook. OpenCode runs them in plugin order, so later hooks see
//!   changes made by earlier hooks." The command is therefore mutable, and
//!   ARC rewrites it (Rewrite, not Guard: no block is documented for this
//!   hook, and none is needed).
//! - opencode.ai/v2/docs/build/plugins: `export default Plugin.define({ id,
//!   async setup(ctx) {...} })` from `@opencode/plugin`; "Plugins under
//!   `.opencode/plugins/` load automatically".
//! - opencode.ai/docs/plugins: "Global plugins use the same discovery
//!   layout under the OpenCode config directory" (`~/.config/opencode/plugins/`),
//!   and direct `.ts` and `.js` files there are loaded. No `opencode.json`
//!   registration is needed for those directories, so ARC writes none.
//!
//! `ShellCreateBefore` names no session or tool call, so the generated
//! plugin names one session per OpenCode process and one call per event
//! object (shared by every ARC plugin instance in that process); the hook
//! digests them like any vendor id. A re-delivery of the same event object
//! sees the already-managed command and passes it through.
use super::super::super::{HookContext, InstallAction, Scope, Vendor};
use super::super::{
    hook_scan::HookScan, DocumentedScope, InstallError, NoticeFacts, NoticeRequest, VendorAdapter,
};
use super::pi::extension::{self, ExtensionSpec};
use arc_ipc::plugins::VendorId;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(crate) struct Adapter;

const SCOPES: &[DocumentedScope] = &[
    DocumentedScope {
        workspace: false,
        paths: &["~/.config/opencode/plugins/"],
    },
    DocumentedScope {
        workspace: true,
        paths: &["<p>/.opencode/plugins/"],
    },
];

pub(crate) const SPEC: ExtensionSpec = ExtensionSpec {
    vendor: VendorId::Opencode,
    file_name: "arc-opencode.ts",
    user_dir: ".config/opencode/plugins",
    workspace_dir: ".opencode/plugins",
    event: "create.before",
    tool: "shell",
    body: include_str!("opencode/plugin.ts"),
    disabled: "ARC_HOOKS_OPENCODE_DISABLED",
};

impl VendorAdapter for Adapter {
    fn id(&self) -> VendorId {
        VendorId::Opencode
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
                (path.clone(), "ARC OpenCode plugin, generated; nothing else in the directory changes"),
                (
                    path.with_file_name(".arc-opencode-<random>.tmp"),
                    "temporary, removed before exit",
                ),
            ],
            command: extension::hook_command(&SPEC, request.executable),
            also: None,
            see: "the shell create.before event OpenCode sends before each shell command: the command and its working directory, with an ARC-generated session and call id.",
            change: "the command of a recognised build or test shell call, rewritten to run through arcctl hook-exec under the local ARC daemon; the working directory, timeout, shell and environment, and every other command, pass unchanged. Full coverage of every process: arcctl launch opencode -- opencode.",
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
            super::super::super::install_notice::installed(Vendor::Opencode, scope, workspace);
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
