// Generated from Rust arc-ipc::plugins by ts-rs 12.0.1 and serde. Do not edit.
// biome-ignore-all format: Preserve reproducible Rust declarations.
// Regenerate: ARC_PLUGINS_EXPORT=1 cargo test -p arc-ipc --lib plugins::typescript::regenerate -- --exact
// Nullable fields are required; vendors arrive in VendorId::ALL order.

export const PLUGINS_CAPABILITY = "plugins.catalogue.v1";
export const PLUGINS_OPERATION_LIST = "plugins.catalogue.v1.list";
export const VENDOR_IDS = ["claude-code","codex","cursor","antigravity","grok-build","kiro","qwen-code","deepseek-harness","pi","command-code","opencode"] as const;
export const PLUGINS_SWITCH_CAPABILITY = "plugins.switch.v1";
export const PLUGINS_SWITCH_OPERATION_SET = "plugins.switch.v1.set";
export const PLUGINS_SWITCHABLE = ["claude-code","codex","cursor","antigravity","grok-build","kiro","qwen-code","deepseek-harness","pi","command-code","opencode"] as const;
export const PLUGINS_CATALOGUE_INFO_CAPABILITY = "plugins.catalogue.info.v1";
export type VendorId = "claude-code" | "codex" | "cursor" | "antigravity" | "grok-build" | "kiro" | "qwen-code" | "deepseek-harness" | "pi" | "command-code" | "opencode";
export type Surface = "cli" | "desktop" | "ide" | "local-agent";
export type AdapterCapability = "session.open" | "session.heartbeat" | "session.close" | "tool.pre" | "tool.post" | "command.rewrite" | "command.block" | "managed.exec" | "process.owner" | "browser.owner" | "worktree.owner" | "conversation.inventory" | "conversation.delete";
export type CapabilityStatus = "documented" | "contract-test" | "runtime-smoke" | "integration-pass" | "release-eligible";
export type Enforcement = "managed" | "rewrite" | "guard" | "observe" | "excluded" | "unsupported";
export type CapabilityDeclaration = { name: AdapterCapability, status: CapabilityStatus, };
export type EventPath = { event: string, enforcement: Enforcement, };
export type VersionRange = { minimum: string, maximum: string, };
export type MarketplaceLink = { url: string, source: string, };
export type InstallRouteKind = "marketplace" | "catalogue" | "local";
export type ListingStatus = "not_submitted" | "submitted" | "listed";
export type InstallRoute = { kind: InstallRouteKind,
/**
 * Exactly one route of a descriptor is primary.
 */
primary: boolean,
/**
 * The command (`local`) or the https search/install URL.
 */
command_or_url: string,
/**
 * The official documentation of a marketplace or catalogue route;
 * `null` for the local fallback.
 */
citation_url: string | null, listing_status: ListingStatus, };
export type OsName = "macos" | "linux" | "windows";
export type CallToActionKind = "install_command" | "no_adapter";
export type CallToAction = { kind: CallToActionKind, text: string, };
export type CatalogueInfo = { summary: string, vendor_os: Array<OsName>, arc_tested_os: Array<OsName>, permission_description: string, call_to_action: CallToAction, };
export type AdapterDescriptor = { vendor_id: VendorId, display_name: string, surface: Surface,
/**
 * Absent for a vendor ARC has no adapter for.
 */
adapter_version: string | null, supported_host_versions: VersionRange | null, capabilities: Array<CapabilityDeclaration>, event_paths: Array<EventPath>, marketplace_link: MarketplaceLink | null, minimum_protocol_version: number,
/**
 * Served only when the request negotiates `plugins.catalogue.info.v1`;
 * absent from the default reply, which stays protocol-1 identical.
 */
info?: CatalogueInfo | null,
/**
 * Phase 5 (G-10, R-017): ordered install routes, served with `info`
 * only when the request negotiates `plugins.catalogue.info.v1`; absent
 * (empty) otherwise, so the default reply stays protocol-1 identical.
 */
install_routes?: Array<InstallRoute>, };
export type Scope = "global" | "user" | "project";
export type UnavailableReason = "timeout" | "unreadable_manifest" | "version_query_failed" | "project_scope_not_requested";
export type Detection = { "state": "not_installed", scope: Scope, } | { "state": "installed", scope: Scope, version: string, location: string, } | { "state": "unavailable", scope: Scope, reason: UnavailableReason, };
export type CoverageMode = "managed" | "rewrite" | "guard" | "observe";
export type Observation<T> = { "availability": "observed", value: T, } | { "availability": "unavailable", reason: string, };
export type VendorRecord = { descriptor: AdapterDescriptor,
/**
 * At most one entry per scope, in global, user, project order.
 */
detections: Array<Detection>, mode: CoverageMode,
/**
 * Plain reason for `mode`, e.g. "ARC has no adapter for this vendor".
 */
mode_reason: string, enabled: Observation<boolean>, connected: Observation<boolean>, local_hook_supported: Observation<boolean>, policy_coverage: Observation<string>, };
export type PluginCatalogueReport = { schema_version: 1,
/**
 * Exactly one record per vendor, in `VendorId::ALL` order.
 */
vendors: Array<VendorRecord>, };
export type CatalogueRequest = { project_root: string | null, catalogue_info?: boolean | null, };
export type SetPluginSwitchRequest = { vendor: VendorId, enabled: boolean, };
export type PluginSwitchState = { vendor: VendorId, enabled: boolean, revision: number, updated_at_ms?: number | null, };
export type PluginSwitchMutation = { vendor: VendorId, before: boolean, after: boolean, changed: boolean, switch: PluginSwitchState, };
export type HealthScope = "user" | "workspace";
export type HealthStep = "hook_command" | "execute_path" | "daemon" | "observe_path";
export type HealthState = { "state": "pass" } | { "state": "fail", failed_step: HealthStep, reason: string,
/**
 * The exact next action, e.g. an `arcctl hooks install` command.
 */
fix: string, } | { "state": "not_installed" } | { "state": "off" };
export type OverrideWarning = { vendor: VendorId, settings_file: string, arc_position: number, overriding_position: number, };
export type VendorHealth = { vendor: VendorId, health: HealthState,
/**
 * The job the probe recorded, labelled as a health probe; absent when
 * no probe job was recorded.
 */
probe_job_id: string | null, override_warnings: Array<OverrideWarning>, };
export type HealthReport = { schema_version: 1, scope: HealthScope,
/**
 * Exactly one entry per switchable vendor, in `switch::SWITCHABLE` order.
 */
vendors: Array<VendorHealth>, };
