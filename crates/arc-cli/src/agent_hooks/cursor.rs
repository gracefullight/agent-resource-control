//! Cursor Shell hook transformation and isolated configuration installer.
#[path = "cursor/guard.rs"]
pub(crate) mod guard;
#[path = "cursor/guard_install.rs"]
pub(crate) mod guard_install;
#[path = "cursor/installer.rs"]
pub(crate) mod installer;

use super::{rewrite_literal, HookContext, InstallAction, Scope, Vendor, VerifiedSurface};
use clap::{Args, ValueEnum};
use serde_json::{json, Value};
use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
};

/// A fallback enforcement grade (ADR-006, R-001; Lane A).
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Grade {
    /// Deny a governed local Shell command and name its managed form
    Guard,
}

/// `--grade` of `hooks install|run`; only Cursor has a fallback grade.
#[derive(Clone, Copy, Debug, Default, Args)]
pub(crate) struct GradeArg {
    /// Cursor only: the Guard fallback grade in place of the default rewrite
    #[arg(long, value_enum, value_name = "GRADE")]
    grade: Option<Grade>,
}

impl GradeArg {
    pub(crate) fn is_guard(self) -> bool {
        self.grade == Some(Grade::Guard)
    }

    /// The install refusal for a grade the vendor does not have.
    pub(super) fn refusal(self, vendor: Vendor) -> Option<&'static str> {
        (self.grade.is_some() && !matches!(vendor, Vendor::Cursor))
            .then_some("--grade guard is only available for cursor; nothing was written.")
    }

    /// Answer a Guard-grade `beforeShellExecution` event in [`guard`],
    /// which writes Cursor's permission response and ends the process;
    /// every other event takes the `default` route.
    pub(super) fn dispatch(
        self,
        vendor: Vendor,
        event: &Value,
        context: &HookContext,
        default: impl FnOnce(Vendor, &Value, &HookContext) -> Option<Value>,
    ) -> Option<Value> {
        let shell =
            event.get("hook_event_name").and_then(Value::as_str) == Some("beforeShellExecution");
        if self.is_guard() && matches!(vendor, Vendor::Cursor) && shell {
            guard::respond(event, context);
        }
        default(vendor, event, context)
    }

    /// Route a Guard-grade install to [`guard_install`]; every other
    /// install takes the `default` route.
    pub(super) fn install(
        self,
        vendor: Vendor,
        scope: Scope,
        workspace: Option<PathBuf>,
        context: &HookContext,
        default: impl FnOnce(Vendor, InstallAction, Scope, Option<PathBuf>, &HookContext) -> ExitCode,
    ) -> ExitCode {
        if self.is_guard() && matches!(vendor, Vendor::Cursor) {
            return guard_install::configure(scope, workspace, context);
        }
        default(vendor, InstallAction::Install, scope, workspace, context)
    }
}

pub(super) fn handle(event: &Value, context: &HookContext) -> Option<Value> {
    handle_verified(event, context, Some(&VerifiedSurface))
}

/// Transform the complete tool input only when the caller supplies surface proof.
pub(super) fn handle_verified(
    event: &Value,
    context: &HookContext,
    surface: Option<&VerifiedSurface>,
) -> Option<Value> {
    if env::var_os("ARC_HOOKS_DISABLED").as_deref() == Some("1".as_ref())
        || env::var_os("ARC_HOOKS_CURSOR_DISABLED").as_deref() == Some("1".as_ref())
        || env::var_os("CURSOR_CODE_REMOTE").as_deref() == Some("true".as_ref())
        || env::var_os("SSH_CONNECTION").is_some()
        || event.get("hook_event_name")?.as_str()? != "preToolUse"
        || event.get("tool_name")?.as_str()? != "Shell"
    {
        return None;
    }
    let input = event.get("tool_input")?.as_object()?;
    let source = input.get("command")?.as_str()?;
    let command = rewrite_literal(source, context, surface)?;
    let command = super::event_key::keyed(super::event_key::CURSOR, event, source, command);
    let mut updated = input.clone();
    updated.insert("command".into(), Value::String(command));
    // Cursor accepts this response without making a permission decision; the
    // operator's recorded session observed the rewritten command at the
    // subsequent beforeShellExecution hook.
    Some(json!({ "updated_input": updated }))
}

pub(crate) fn configure(
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
) -> Result<(), &'static str> {
    let result = installer::configure(action, scope, workspace, context);
    if result.is_ok() && matches!(action, InstallAction::Install) {
        super::install_notice::installed(super::Vendor::Cursor, scope, workspace);
    }
    result
}

#[cfg(test)]
#[allow(dead_code)] // Integration fixtures call this seam through the owned module.
pub(crate) fn configure_intercepted(
    action: InstallAction,
    scope: Scope,
    workspace: Option<&Path>,
    context: &HookContext,
    on_contention: impl FnOnce(),
    before_check: impl FnOnce(),
) -> Result<(), &'static str> {
    installer::configure_intercepted(
        action,
        scope,
        workspace,
        context,
        on_contention,
        before_check,
    )
}
