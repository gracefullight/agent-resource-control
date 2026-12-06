// Generated from Rust arc-ipc::plugins::sdk by ts-rs 12.0.1 and serde. Do not edit.
// Rust is the source of truth (SRS §5.4); its structure wins over the SRS sketch.
// Regenerate: ARC_SDK_EXPORT=1 cargo test -p arc-ipc --lib plugins::sdk_typescript::regenerate -- --exact
// Nullable fields are required on output; absent ones decode as null.

export const PROTOCOL_VERSION = 1;
export const MAX_ENVELOPE_BYTES = 1048576;
export const MAX_RESULT_BYTES = 262144;
export const MAX_ADAPTER_ID_BYTES = 64;
export const OFFICIAL_VENDOR_IDS = ["claude-code","codex","cursor","antigravity","grok-build","kiro","qwen-code","deepseek-harness","pi","command-code","opencode"] as const;
export const COMMUNITY_SWITCH_ENV = "ARC_COMMUNITY_ADAPTERS_DISABLED";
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
export type ToolExecutionEnvelope = {
/**
 * The community adapter id ([`is_community_adapter_id`]).
 */
adapter_id: string,
/**
 * The adapter's host instance, as the adapter names it.
 */
instance_id: string, session_id: string | null, tool_call_id: string, event_id: string,
/**
 * Absolute working directory of the call.
 */
working_directory: string | null, original_argv: Array<string> | null, original_shell_command: string | null,
/**
 * The host's execution surface, e.g. `shell`.
 */
execution_surface: string,
/**
 * RFC 3339 time the adapter observed the call.
 */
timestamp: string, };
export type AdapterPreExecutionResult = { "kind": "replace", replacement: string, passthrough_fields: Record<string, unknown>, } | { "kind": "allow" } | { "kind": "block", reason: string, } | { "kind": "observe", reason: string, };
