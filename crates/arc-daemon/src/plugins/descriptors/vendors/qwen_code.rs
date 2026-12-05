//! Qwen Code (`VendorId::QwenCode`): this vendor's descriptor, promoted by
//! the phase-2 integration for the paths Lane A (`arc-cli/src/agent_hooks/vendors/qwen_code.rs`) proves.
//! A capability is `contract-test` only where a named passing test exercises
//! it; every other hook is `unsupported`. The events were never recorded from
//! a real Qwen Code binary, so the adapter declares no tested host range
//! (contract.md "Tested range"; the Codex precedent): the resolution stays
//! Observe with its reason, never Rewrite or Managed.
use super::super::build;
use arc_ipc::plugins::{
    AdapterCapability::*, AdapterDescriptor, CapabilityStatus::*, Enforcement::*, VendorId,
};

/// PreToolUse/`run_shell_command` `hookSpecificOutput.updatedInput` rewrite
/// with `permissionDecision: allow` (qwen-code-docs hooks.md), installed per
/// user and workspace scope by `arcctl hooks install qwen-code`
/// (`vendor_lane_a::qwen_code::qwen_code_vnd_002_vnd_005_at_plg_01_install_health_and_verbatim_undo_restore_both_scopes`,
/// `vendor_lane_a::qwen_code::qwen_code_vnd_009_at_plg_01_rewrite_waits_runs_once_unchanged_and_a_duplicate_joins_its_job`).
/// SessionStart and PostToolUse are documented and not handled.
pub(crate) fn descriptor() -> AdapterDescriptor {
    build(
        VendorId::QwenCode,
        Some(None),
        &[
            (SessionOpen, Documented),
            (ToolPre, ContractTest),
            (ToolPost, Documented),
            (CommandRewrite, ContractTest),
        ],
        &[
            ("PreToolUse", Rewrite),
            ("PostToolUse", Unsupported),
            ("SessionStart", Unsupported),
        ],
    )
}
