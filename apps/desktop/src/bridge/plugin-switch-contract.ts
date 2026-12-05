// Structural decoders for the Rust-generated plugins.switch.v1 records
// (Lane A). The daemon is authoritative; a reply is accepted only when it
// answers the exact request that produced it.
import {
  PLUGINS_SWITCHABLE,
  type PluginSwitchMutation,
  type PluginSwitchState,
  type SetPluginSwitchRequest,
} from "@/bridge/plugins.generated";

const MAX_SAFE = Number.MAX_SAFE_INTEGER;
const keysOf = (v: object) => Object.keys(v).sort().join(",");
const record = (v: unknown): v is Record<string, unknown> =>
  v !== null && typeof v === "object" && !Array.isArray(v);
const switchable = (v: unknown): v is SetPluginSwitchRequest["vendor"] =>
  typeof v === "string" &&
  (PLUGINS_SWITCHABLE as readonly string[]).includes(v);
const count = (v: unknown): v is number =>
  typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= MAX_SAFE;

export function isSetPluginSwitchRequest(
  v: unknown,
): v is SetPluginSwitchRequest {
  return (
    record(v) &&
    keysOf(v) === "enabled,vendor" &&
    switchable(v.vendor) &&
    typeof v.enabled === "boolean"
  );
}

export function isPluginSwitchState(v: unknown): v is PluginSwitchState {
  if (!record(v)) return false;
  const keys = keysOf(v);
  if (
    keys !== "enabled,revision,vendor" &&
    keys !== "enabled,revision,updated_at_ms,vendor"
  )
    return false;
  if (
    !switchable(v.vendor) ||
    typeof v.enabled !== "boolean" ||
    !count(v.revision)
  )
    return false;
  // Absent only for the default ON / revision-0 state, never a guessed OFF.
  return v.updated_at_ms === undefined
    ? v.enabled && v.revision === 0
    : count(v.updated_at_ms);
}

export function isPluginSwitchMutation(
  v: unknown,
  request: SetPluginSwitchRequest,
): v is PluginSwitchMutation {
  return (
    record(v) &&
    keysOf(v) === "after,before,changed,switch,vendor" &&
    v.vendor === request.vendor &&
    typeof v.before === "boolean" &&
    v.after === request.enabled &&
    v.changed === (v.before !== v.after) &&
    isPluginSwitchState(v.switch) &&
    v.switch.vendor === request.vendor &&
    v.switch.enabled === v.after
  );
}

// The reply guard for a valid request, or null for a request the client
// must refuse before invoking (e.g. a vendor without a switch).
export function pluginSwitchReplyGuard(
  request: unknown,
): ((v: unknown) => v is PluginSwitchMutation) | null {
  if (!isSetPluginSwitchRequest(request)) return null;
  return (v: unknown): v is PluginSwitchMutation =>
    isPluginSwitchMutation(v, request);
}
