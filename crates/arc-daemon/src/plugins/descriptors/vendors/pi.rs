//! Pi (`VendorId::Pi`): this vendor's descriptor, promoted by
//! the phase-2 integration for the paths Lane C (`arc-cli/src/agent_hooks/vendors/pi.rs`) proves.
//! A capability is `contract-test` only where a named passing test exercises
//! it; every other hook is `unsupported`. The events were never recorded from
//! a real Pi binary, so the adapter declares no tested host range
//! (contract.md "Tested range"; the Codex precedent): the resolution stays
//! Observe with its reason, never Rewrite or Managed.
use super::super::build;
use arc_ipc::plugins::{
    AdapterCapability::*, AdapterDescriptor, CapabilityStatus::*, Enforcement::*, VendorId,
};

/// A generated extension whose `tool_call` handler replaces the mutable
/// `event.input.command` (docs.pi.dev extensions), per user and workspace
/// scope
/// (`vendor_lane_c::vendors::pi_managed_command_waits_on_a_held_permit_and_a_redelivered_tool_call_joins_the_same_job`,
/// `vendor_lane_c::vendors::pi_notice_dry_run_health_and_undo_restore_both_scopes_byte_for_byte`,
/// `vendor_lane_c::vendors::pi_switch_off_passes_through_and_an_unavailable_arcctl_or_daemon_fails_open`).
/// `tool_execution_end` and `user_bash` are documented and not handled.
pub(crate) fn descriptor() -> AdapterDescriptor {
    build(
        VendorId::Pi,
        Some(None),
        &[
            (ToolPre, ContractTest),
            (ToolPost, Documented),
            (CommandRewrite, ContractTest),
        ],
        &[
            ("tool_call", Rewrite),
            ("tool_execution_end", Unsupported),
            ("user_bash", Unsupported),
        ],
    )
}
