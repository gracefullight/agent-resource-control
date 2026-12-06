// Generated from Rust arc-ipc::{power, resource_control, setup} by ts-rs 12.0.1. Do not edit.
// biome-ignore-all format: Preserve reproducible ts-rs declarations.
// Timestamps are validated integers in 0..=9007199254740991.
// Regenerate: ARC_INSTALL_RELEASE_EXPORT=1 cargo test -p arc-ipc --lib install_release_typescript::regenerate -- --exact

export const POWER_OPERATION = "power.state";
export const POWER_SCHEMA_VERSION = 1;
export const CAPABILITIES_OPERATION = "daemon.capabilities";
export const CAPABILITIES_SCHEMA_VERSION = 1;
export const SETUP_OPERATION = "setup.status";
export const SETUP_SCHEMA_VERSION = 1;
export const SETUP_RECOVERY_COMMAND = "arcctl setup install --yes";
export type PowerSource = "ac" | "battery" | "unsupported";
export type LowPowerMode = "on" | "off" | "unsupported";
export type ThermalPressure = "nominal" | "moderate" | "serious" | "critical" | "unsupported";
export type PowerReason = "on_battery" | "low_power_mode" | "thermal_serious";
export type PowerState = { schema_version: number, source: PowerSource,
/**
 * The internal battery's charge, 0..=100; absent when the host has no
 * battery or the level cannot be read. Never `0` for "no battery".
 */
battery_percent?: number | null, low_power_mode: LowPowerMode, thermal_pressure: ThermalPressure,
/**
 * Wall-clock milliseconds of the sample.
 */
sampled_at_ms: number, };
export type Platform = "macos" | "linux" | "windows" | "other";
export type CapabilityState = "supported" | "partial" | "unsupported";
export type ResourceControl = {
/**
 * An OS-enforced memory cap on a job (SRS L585).
 */
hard_ram_limit: CapabilityState,
/**
 * An OS-enforced cap on a job's whole process group (SRS L584).
 */
hard_process_group_limit: CapabilityState,
/**
 * Stopping a job's process group after an identity re-check (SRS L584).
 */
process_group_control: CapabilityState,
/**
 * Admission and priority control (SRS L2470).
 */
admission_priority_control: CapabilityState, };
export type DaemonCapabilities = { schema_version: number, platform: Platform, resource_control: ResourceControl, };
export type SetupMode = "not_installed" | "full" | "least_privilege";
export type ReducedCapability = "login_service";
export type LeastPrivilegeReason = "flag" | "launchctl_refused";
export type SetupStatus = { schema_version: number, mode: SetupMode,
/**
 * Empty unless `mode` is `least_privilege`.
 */
reduced: Array<ReducedCapability>,
/**
 * Present only when `mode` is `least_privilege`.
 */
reason: LeastPrivilegeReason | null,
/**
 * [`RECOVERY_COMMAND`] only when `mode` is `least_privilege`.
 */
recovery_command: string | null, };
