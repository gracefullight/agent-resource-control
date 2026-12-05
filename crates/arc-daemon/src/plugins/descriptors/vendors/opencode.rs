//! OpenCode (`VendorId::Opencode`): this vendor's descriptor, promoted by
//! the phase-2 integration for the paths Lane C (`arc-cli/src/agent_hooks/vendors/opencode.rs`) proves.
//! A capability is `contract-test` only where a named passing test exercises
//! it; every other hook is `unsupported`. The events were never recorded from
//! a real OpenCode binary, so the adapter declares no tested host range
//! (contract.md "Tested range"; the Codex precedent): the resolution stays
//! Observe with its reason, never Rewrite or Managed.
use super::super::build;
use arc_ipc::plugins::{
    AdapterCapability::*, AdapterDescriptor, CapabilityStatus::*, Enforcement::*, VendorId,
};

/// A generated plugin whose `shell.hook("create.before")` replaces
/// `event.command` (opencode.ai/v2/docs/build/plugins/server: "Modify shell
/// commands… before execution"), per user and workspace scope
/// (`vendor_lane_c::vendors::opencode_managed_command_waits_on_a_held_permit_and_a_redelivered_event_joins_the_same_job`,
/// `vendor_lane_c::vendors::opencode_notice_dry_run_health_and_undo_restore_both_scopes_byte_for_byte`,
/// `vendor_lane_c::vendors::opencode_switch_off_passes_through_and_an_unavailable_arcctl_or_daemon_fails_open`).
/// `tool.hook("execute.before")` is documented and not handled.
pub(crate) fn descriptor() -> AdapterDescriptor {
    build(
        VendorId::Opencode,
        Some(None),
        &[(ToolPre, ContractTest), (CommandRewrite, ContractTest)],
        &[
            ("shell.hook(\"create.before\")", Rewrite),
            ("tool.hook(\"execute.before\")", Unsupported),
        ],
    )
}
