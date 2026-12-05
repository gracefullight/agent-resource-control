//! DeepSeek Harness (`VendorId::DeepseekHarness`): this vendor's descriptor, promoted by
//! the phase-2 integration for the paths Lane B (`arc-cli/src/agent_hooks/vendors/deepseek_harness.rs`) proves.
//! A capability is `contract-test` only where a named passing test exercises
//! it; every other hook is `unsupported`. The events were never recorded from
//! a real DeepSeek Harness binary, so the adapter declares no tested host range
//! (contract.md "Tested range"; the Codex precedent): the resolution stays
//! Observe with its reason, never Rewrite or Managed.
use super::super::build;
use arc_ipc::plugins::{
    AdapterCapability::*, AdapterDescriptor, CapabilityStatus::*, Enforcement::*, VendorId,
};

/// A Cordis `tools/pre-execute` plugin answering `{kind: 'deny', reason}`
/// with ARC's managed command (deepseek-ai/deepseek-harness
/// docs/tool-execution-pipeline.md, docs/subsystems/tools.md: "Arguments
/// cannot be rewritten"), registered in the user (profile) layer
/// `$DSH_HOME/cordis.patch.yml` only
/// (`vendor_lane_b::deepseek_harness::deepseek_harness_plugin_denies_and_the_named_managed_command_runs_once_under_the_held_permit`,
/// `vendor_lane_b::deepseek_harness::deepseek_harness_install_and_uninstall_restore_the_profile_layer_with_consent_and_verbatim_undo`).
pub(crate) fn descriptor() -> AdapterDescriptor {
    build(
        VendorId::DeepseekHarness,
        Some(None),
        &[(ToolPre, ContractTest), (CommandBlock, ContractTest)],
        &[("tools/pre-execute", Guard)],
    )
}
