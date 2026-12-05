//! Kiro (`VendorId::Kiro`): this vendor's descriptor, promoted by
//! the phase-2 integration for the paths Lane B (`arc-cli/src/agent_hooks/vendors/kiro.rs`) proves.
//! A capability is `contract-test` only where a named passing test exercises
//! it; every other hook is `unsupported`. The events were never recorded from
//! a real Kiro binary, so the adapter declares no tested host range
//! (contract.md "Tested range"; the Codex precedent): the resolution stays
//! Observe with its reason, never Rewrite or Managed.
use super::super::build;
use arc_ipc::plugins::{
    AdapterCapability::*, AdapterDescriptor, CapabilityStatus::*, Enforcement::*, VendorId,
};

/// PreToolUse exit-2 block naming ARC's managed command (kiro.dev CLI hooks),
/// per user and workspace scope; no command rewrite (SRS §5.3 L369)
/// (`vendor_lane_b::kiro::kiro_guard_denies_and_the_named_managed_command_runs_once_under_the_held_permit`,
/// `vendor_lane_b::kiro::kiro_install_and_uninstall_restore_both_scopes_with_consent_and_verbatim_undo`).
/// The Managed Launcher fallback is `arcctl launch kiro`
/// (`vendor_lane_b::kiro::kiro_launch_runs_the_fixture_agent_under_arc_management`).
pub(crate) fn descriptor() -> AdapterDescriptor {
    build(
        VendorId::Kiro,
        Some(None),
        &[
            (SessionOpen, Documented),
            (ToolPre, ContractTest),
            (ToolPost, Documented),
            (CommandBlock, ContractTest),
        ],
        &[
            ("PreToolUse", Guard),
            ("PostToolUse", Unsupported),
            ("SessionStart", Unsupported),
        ],
    )
}
