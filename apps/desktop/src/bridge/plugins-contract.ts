// Structural decoder for the Rust-generated plugins.catalogue.v1 record.
// The daemon record is authoritative; this rejects malformed or reordered
// replies before a view renders them. It keeps no vendor name table.
import {
  type AdapterDescriptor,
  type CatalogueInfo,
  type Detection,
  type PluginCatalogueReport,
  VENDOR_IDS,
  type VendorRecord,
} from "@/bridge/plugins.generated";

const exact = (
  v: unknown,
  keys: readonly string[],
): v is Record<string, unknown> =>
  v !== null &&
  typeof v === "object" &&
  !Array.isArray(v) &&
  Object.keys(v).length === keys.length &&
  keys.every((k) => Object.hasOwn(v, k));
const oneOf = (v: unknown, choices: readonly string[]): v is string =>
  typeof v === "string" && choices.includes(v);
const text = (v: unknown): v is string =>
  typeof v === "string" &&
  v.length > 0 &&
  v.length <= 128 &&
  // biome-ignore lint/suspicious/noControlCharactersInRegex: reject control text
  !/[\u0000-\u001f\u007f]/.test(v);
const version = (v: unknown): v is string =>
  typeof v === "string" && v.length <= 32 && /^\d+(\.\d+)*$/.test(v);
const https = (v: unknown): v is string =>
  typeof v === "string" &&
  v.length <= 512 &&
  /^https:\/\/[\x21-\x7e]+$/.test(v);
const path = (v: unknown): v is string =>
  typeof v === "string" &&
  v.startsWith("/") &&
  v.length <= 4096 &&
  !v.includes("\0");

const SURFACES = ["cli", "desktop", "ide", "local-agent"] as const;
const CAPABILITIES = [
  "session.open",
  "session.heartbeat",
  "session.close",
  "tool.pre",
  "tool.post",
  "command.rewrite",
  "command.block",
  "managed.exec",
  "process.owner",
  "browser.owner",
  "worktree.owner",
  "conversation.inventory",
  "conversation.delete",
] as const;
const STATUSES = [
  "documented",
  "contract-test",
  "runtime-smoke",
  "integration-pass",
  "release-eligible",
] as const;
const ENFORCEMENTS = [
  "managed",
  "rewrite",
  "guard",
  "observe",
  "excluded",
  "unsupported",
] as const;
const SCOPES = ["global", "user", "project"] as const;
const REASONS = [
  "timeout",
  "unreadable_manifest",
  "version_query_failed",
  "project_scope_not_requested",
] as const;
const MODES = ["managed", "rewrite", "guard", "observe"] as const;

function unique(values: unknown[]): boolean {
  return new Set(values).size === values.length;
}

const OS_NAMES = ["macos", "linux", "windows"] as const;
const INSTALL_PREFIX = "arcctl hooks install ";
const infoText = (v: unknown): v is string =>
  typeof v === "string" &&
  v.length > 0 &&
  new TextEncoder().encode(v).length <= 512 &&
  // biome-ignore lint/suspicious/noControlCharactersInRegex: reject control text
  !/[\u0000-\u001f\u007f-\u009f]/.test(v);
const osList = (v: unknown): v is string[] =>
  Array.isArray(v) && v.every((os) => oneOf(os, OS_NAMES)) && unique(v);

// plugins.catalogue.info.v1 (VND-011): the same rules as Rust
// CatalogueInfo::is_valid. Only an adapter may carry an install command and
// an ARC-tested OS; a no-adapter statement never names arcctl.
function catalogueInfo(v: unknown, adapter: boolean): v is CatalogueInfo {
  if (
    !exact(v, [
      "summary",
      "vendor_os",
      "arc_tested_os",
      "permission_description",
      "call_to_action",
    ])
  )
    return false;
  const action = v.call_to_action;
  if (!exact(action, ["kind", "text"]) || !infoText(action.text)) return false;
  if (!osList(v.vendor_os) || !osList(v.arc_tested_os)) return false;
  const vendorOs = v.vendor_os;
  const tested = v.arc_tested_os;
  return (
    infoText(v.summary) &&
    infoText(v.permission_description) &&
    tested.every((os) => vendorOs.includes(os)) &&
    (action.kind === "install_command"
      ? adapter && action.text.startsWith(INSTALL_PREFIX)
      : action.kind === "no_adapter" &&
        !adapter &&
        !action.text.includes("arcctl") &&
        tested.length === 0)
  );
}

const DESCRIPTOR_KEYS = [
  "vendor_id",
  "display_name",
  "surface",
  "adapter_version",
  "supported_host_versions",
  "capabilities",
  "event_paths",
  "marketplace_link",
  "minimum_protocol_version",
] as const;

// Phase 5 (G-10, R-017): the ordered install routes, the same rules as
// Rust InstallRoute::is_valid_for and AdapterDescriptor::is_valid.
const ROUTE_KINDS = ["marketplace", "catalogue", "local"] as const;
const LISTING_STATUSES = ["not_submitted", "submitted", "listed"] as const;
export const LOCAL_INSTALL_PREFIX = "arcctl plugins install ";
function installRoutes(v: unknown, id: string): boolean {
  if (!Array.isArray(v) || v.length === 0 || v.length > 4) return false;
  const valid = v.every(
    (r) =>
      exact(r, [
        "kind",
        "primary",
        "command_or_url",
        "citation_url",
        "listing_status",
      ]) &&
      oneOf(r.kind, ROUTE_KINDS) &&
      typeof r.primary === "boolean" &&
      oneOf(r.listing_status, LISTING_STATUSES) &&
      (r.kind === "local"
        ? r.command_or_url === `${LOCAL_INSTALL_PREFIX}${id}` &&
          r.citation_url === null &&
          r.listing_status === "not_submitted"
        : https(r.command_or_url) && https(r.citation_url)),
  );
  return (
    valid &&
    v.filter((r) => r.primary === true).length === 1 &&
    v.filter((r) => r.kind === "local").length === 1
  );
}

function descriptor(v: unknown, id: string): v is AdapterDescriptor {
  // The default reply is protocol-1 exact; `info` (and, since Phase 5, the
  // non-empty `install_routes`) appear only when the request negotiated
  // plugins.catalogue.info.v1.
  const withInfo =
    v !== null && typeof v === "object" && Object.hasOwn(v, "info");
  const withRoutes = withInfo && Object.hasOwn(v as object, "install_routes");
  const keys: readonly string[] = withInfo
    ? [...DESCRIPTOR_KEYS, "info", ...(withRoutes ? ["install_routes"] : [])]
    : DESCRIPTOR_KEYS;
  if (!exact(v, keys)) return false;
  if (
    withInfo &&
    v.info !== null &&
    !catalogueInfo(v.info, v.adapter_version !== null)
  )
    return false;
  if (withRoutes && !installRoutes(v.install_routes, id)) return false;
  const range = v.supported_host_versions;
  const link = v.marketplace_link;
  return (
    v.vendor_id === id &&
    text(v.display_name) &&
    oneOf(v.surface, SURFACES) &&
    (v.adapter_version === null || version(v.adapter_version)) &&
    (range === null ||
      (exact(range, ["minimum", "maximum"]) &&
        version(range.minimum) &&
        version(range.maximum))) &&
    Array.isArray(v.capabilities) &&
    v.capabilities.length <= CAPABILITIES.length &&
    v.capabilities.every(
      (c) =>
        exact(c, ["name", "status"]) &&
        oneOf(c.name, CAPABILITIES) &&
        oneOf(c.status, STATUSES),
    ) &&
    unique(v.capabilities.map((c) => (c as { name: string }).name)) &&
    Array.isArray(v.event_paths) &&
    v.event_paths.length <= 32 &&
    v.event_paths.every(
      (e) =>
        exact(e, ["event", "enforcement"]) &&
        text(e.event) &&
        oneOf(e.enforcement, ENFORCEMENTS),
    ) &&
    unique(v.event_paths.map((e) => (e as { event: string }).event)) &&
    (link === null ||
      (exact(link, ["url", "source"]) &&
        https(link.url) &&
        https(link.source))) &&
    v.minimum_protocol_version === 1
  );
}

function detection(v: unknown): v is Detection {
  if (exact(v, ["state", "scope"]))
    return v.state === "not_installed" && oneOf(v.scope, SCOPES);
  if (exact(v, ["state", "scope", "version", "location"]))
    return (
      v.state === "installed" &&
      oneOf(v.scope, SCOPES) &&
      text(v.version) &&
      path(v.location)
    );
  if (exact(v, ["state", "scope", "reason"]))
    return (
      v.state === "unavailable" &&
      oneOf(v.scope, SCOPES) &&
      oneOf(v.reason, REASONS) &&
      (v.reason !== "project_scope_not_requested" || v.scope === "project")
    );
  return false;
}

function observation(v: unknown, value: (x: unknown) => boolean): boolean {
  if (exact(v, ["availability", "value"]))
    return v.availability === "observed" && value(v.value);
  return (
    exact(v, ["availability", "reason"]) &&
    v.availability === "unavailable" &&
    text(v.reason)
  );
}
const flag = (x: unknown) => typeof x === "boolean";

function record(v: unknown, id: string): v is VendorRecord {
  if (
    !exact(v, [
      "descriptor",
      "detections",
      "mode",
      "mode_reason",
      "enabled",
      "connected",
      "local_hook_supported",
      "policy_coverage",
    ])
  )
    return false;
  if (
    !descriptor(v.descriptor, id) ||
    !Array.isArray(v.detections) ||
    v.detections.length > 3
  )
    return false;
  if (!v.detections.every(detection)) return false;
  const ranks = v.detections.map((d) => SCOPES.indexOf((d as Detection).scope));
  return (
    ranks.every((rank, i) => {
      const prev = ranks[i - 1];
      return i === 0 || (prev !== undefined && prev < rank);
    }) &&
    oneOf(v.mode, MODES) &&
    text(v.mode_reason) &&
    observation(v.enabled, flag) &&
    observation(v.connected, flag) &&
    observation(v.local_hook_supported, flag) &&
    observation(v.policy_coverage, text)
  );
}

export function isPluginCatalogueReport(
  value: unknown,
): value is PluginCatalogueReport {
  return (
    exact(value, ["schema_version", "vendors"]) &&
    value.schema_version === 1 &&
    Array.isArray(value.vendors) &&
    value.vendors.length === VENDOR_IDS.length &&
    VENDOR_IDS.every((id, i) => record((value.vendors as unknown[])[i], id))
  );
}
