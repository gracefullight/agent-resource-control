// Phase 4 closeout reply validation (contract wave 1). Mirrors
// GovernorSwitchKey::DIAGNOSTICS of arc-ipc::governor.
import type { DiagnosticsSwitchKey } from "@/bridge/diagnostics.types";

export const DIAGNOSTICS_SWITCH_KEYS: readonly DiagnosticsSwitchKey[] = [
  "diagnostics.local",
];
export function isDiagnosticsSwitchKey(v: unknown): v is DiagnosticsSwitchKey {
  return (
    typeof v === "string" && (DIAGNOSTICS_SWITCH_KEYS as string[]).includes(v)
  );
}
