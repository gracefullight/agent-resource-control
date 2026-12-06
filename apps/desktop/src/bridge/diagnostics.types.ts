// Phase 4 closeout wire records (contract wave 1,
// .arc-verify/phase-4-closeout/contract.md). Mirrors the diagnostics.local
// key of arc-ipc::governor (GovernorSwitchKey::LocalDiagnostics); the
// daemon is authoritative and every reply is validated in
// diagnostics-contract.ts and learning-contract.ts.

// Served by policy_switch_get/policy_switch_set (SRS 15.5 L2155, default ON).
export type DiagnosticsSwitchKey = "diagnostics.local";
