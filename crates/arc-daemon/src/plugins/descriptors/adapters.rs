//! The three vendors ARC has a hook adapter for (`arc-cli/src/agent_hooks`).
//! A capability is `contract-test` only where a named passing test
//! exercises it; a documented vendor event ARC does not handle is
//! `documented` and its path `unsupported`. Cursor's beforeShellExecution
//! is the Guard grade's path, installed only by the explicit
//! `--grade guard` install (the default install writes the preToolUse
//! rewrite alone).
//!
//! Range basis (contract.md, closing.md VND-004 item 5): Claude Code is the
//! recorded 2.1.327 events (`agent_hooks_claude`,
//! `binary::claude_hook_lane`); Cursor is the recorded cursor-agent
//! 2026.11.13 events (`agent_hooks_cursor`, `binary::cursor_hook_lane`);
//! Codex events carry no version
//! (`agent_test_journey::at_trf_01_codex_claude_installed_hooks_share_one_build_slot`),
//! so Codex has no tested range.
use super::build;
use arc_ipc::plugins::{
    AdapterCapability::*, AdapterDescriptor, CapabilityStatus::*, Enforcement::*, VendorId,
    VersionRange,
};

fn exactly(version: &str) -> Option<VersionRange> {
    Some(VersionRange {
        minimum: version.into(),
        maximum: version.into(),
    })
}

/// PreToolUse/Bash `updatedInput` rewrite
/// (`agent_hooks_claude::production_hook_rewrites_the_documented_event_without_execution`);
/// SessionStart/SessionEnd observations (`phase1_event_audit::lifecycle`).
pub(super) fn claude_code() -> AdapterDescriptor {
    build(
        VendorId::ClaudeCode,
        Some(exactly("2.1.327")),
        &[
            (SessionOpen, ContractTest),
            (SessionClose, ContractTest),
            (ToolPre, ContractTest),
            (ToolPost, Documented),
            (CommandRewrite, ContractTest),
        ],
        &[
            ("PreToolUse", Rewrite),
            ("PostToolUse", Unsupported),
            ("SessionStart", Observe),
            ("SessionEnd", Observe),
        ],
    )
}

/// PreToolUse `permissionDecision: allow` + `updatedInput` rewrite
/// (`agent_test_journey::at_trf_01_codex_claude_installed_hooks_share_one_build_slot`).
pub(super) fn codex() -> AdapterDescriptor {
    build(
        VendorId::Codex,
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

/// preToolUse/Shell `updated_input` rewrite
/// (`agent_hooks_cursor::production_cli_rewrites_valid_events_and_fails_open_for_invalid_json`);
/// the Guard fallback grade's beforeShellExecution `permission: deny`
/// (`arcctl hooks install cursor --grade guard`;
/// `guard_grade::adr_006_guard_denies_a_governed_build_with_zero_starts_and_names_the_managed_command`).
pub(super) fn cursor() -> AdapterDescriptor {
    build(
        VendorId::Cursor,
        Some(exactly("2026.11.13")),
        &[
            (ToolPre, ContractTest),
            (ToolPost, Documented),
            (CommandRewrite, ContractTest),
            (CommandBlock, ContractTest),
        ],
        &[
            ("preToolUse", Rewrite),
            ("postToolUse", Unsupported),
            ("beforeShellExecution", Guard),
        ],
    )
}
