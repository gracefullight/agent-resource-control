// Phase 5 reply validation (contract wave 1, frozen;
// .arc-verify/phase-5-install-release/contract.md). Mirrors
// arc-ipc::power::decode_result, arc-ipc::resource_control::decode_result
// and arc-ipc::setup::decode_result; the daemon is authoritative.
import {
  type DaemonCapabilities,
  type PowerReason,
  type PowerState,
  SETUP_RECOVERY_COMMAND,
  type SetupStatus,
} from "@/bridge/install-release.generated";

const record = (v: unknown): v is Record<string, unknown> =>
  v !== null && typeof v === "object" && !Array.isArray(v);
function exact(v: Record<string, unknown>, keys: readonly string[]): boolean {
  const all = Object.keys(v);
  return all.length === keys.length && keys.every((k) => Object.hasOwn(v, k));
}
const oneOf = (v: unknown, choices: readonly string[]): boolean =>
  typeof v === "string" && choices.includes(v);
const MAX_SAFE = Number.MAX_SAFE_INTEGER;

export const POWER_REASONS: readonly PowerReason[] = [
  "on_battery",
  "low_power_mode",
  "thermal_serious",
];

export function isPowerState(v: unknown): v is PowerState {
  if (!record(v)) return false;
  const withBattery = Object.hasOwn(v, "battery_percent");
  const keys = [
    "schema_version",
    "source",
    "low_power_mode",
    "thermal_pressure",
    "sampled_at_ms",
    ...(withBattery ? ["battery_percent"] : []),
  ];
  if (!exact(v, keys) || v.schema_version !== 1) return false;
  const percent = v.battery_percent;
  // A host without a battery omits the level; it is never reported as 0.
  const batteryValid =
    !withBattery ||
    (typeof percent === "number" &&
      Number.isInteger(percent) &&
      percent >= 0 &&
      percent <= 100 &&
      v.source !== "unsupported");
  return (
    oneOf(v.source, ["ac", "battery", "unsupported"]) &&
    oneOf(v.low_power_mode, ["on", "off", "unsupported"]) &&
    oneOf(v.thermal_pressure, [
      "nominal",
      "moderate",
      "serious",
      "critical",
      "unsupported",
    ]) &&
    batteryValid &&
    typeof v.sampled_at_ms === "number" &&
    Number.isSafeInteger(v.sampled_at_ms) &&
    v.sampled_at_ms >= 0 &&
    v.sampled_at_ms <= MAX_SAFE
  );
}

/** The same mapping as Rust PowerState::reasons, in POWER_REASONS order. */
export function powerReasons(state: PowerState): PowerReason[] {
  const reasons: PowerReason[] = [];
  if (state.source === "battery") reasons.push("on_battery");
  if (state.low_power_mode === "on") reasons.push("low_power_mode");
  if (
    state.thermal_pressure === "serious" ||
    state.thermal_pressure === "critical"
  )
    reasons.push("thermal_serious");
  return reasons;
}

const STATES = ["supported", "partial", "unsupported"] as const;
export function isDaemonCapabilities(v: unknown): v is DaemonCapabilities {
  if (
    !record(v) ||
    !exact(v, ["schema_version", "platform", "resource_control"]) ||
    v.schema_version !== 1 ||
    !oneOf(v.platform, ["macos", "linux", "windows", "other"])
  )
    return false;
  const control = v.resource_control;
  return (
    record(control) &&
    exact(control, [
      "hard_ram_limit",
      "hard_process_group_limit",
      "process_group_control",
      "admission_priority_control",
    ]) &&
    // A hard limit is enforced or not; never partially hard.
    oneOf(control.hard_ram_limit, ["supported", "unsupported"]) &&
    oneOf(control.hard_process_group_limit, ["supported", "unsupported"]) &&
    oneOf(control.process_group_control, STATES) &&
    oneOf(control.admission_priority_control, STATES)
  );
}

export function isSetupStatus(v: unknown): v is SetupStatus {
  if (
    !record(v) ||
    !exact(v, [
      "schema_version",
      "mode",
      "reduced",
      "reason",
      "recovery_command",
    ]) ||
    v.schema_version !== 1 ||
    !Array.isArray(v.reduced) ||
    !v.reduced.every((r) => r === "login_service") ||
    new Set(v.reduced).size !== v.reduced.length
  )
    return false;
  if (v.mode === "least_privilege")
    return (
      v.reduced.length > 0 &&
      oneOf(v.reason, ["flag", "launchctl_refused"]) &&
      v.recovery_command === SETUP_RECOVERY_COMMAND
    );
  return (
    (v.mode === "full" || v.mode === "not_installed") &&
    v.reduced.length === 0 &&
    v.reason === null &&
    v.recovery_command === null
  );
}
