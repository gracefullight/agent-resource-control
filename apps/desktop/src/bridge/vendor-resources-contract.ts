import { VENDOR_IDS } from "@/bridge/plugins.generated";
import type {
  VendorMetric,
  VendorResources,
} from "@/bridge/vendor-resources.types";

const integer = (v: unknown): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const object = (v: unknown, keys: string[]): v is Record<string, unknown> =>
  v !== null &&
  typeof v === "object" &&
  !Array.isArray(v) &&
  Object.keys(v).length === keys.length &&
  keys.every((key) => Object.hasOwn(v, key));

function metric(v: unknown, cpu: boolean, jobs: number): v is VendorMetric {
  if (
    !object(v, [
      "value",
      "availability",
      "basis",
      "reason",
      "measured_jobs",
      "eligible_jobs",
    ]) ||
    !integer(v.measured_jobs) ||
    !integer(v.eligible_jobs) ||
    v.measured_jobs > v.eligible_jobs ||
    v.eligible_jobs > jobs ||
    typeof v.basis !== "string" ||
    !(cpu
      ? [
          "tree_samples",
          "waited_rusage",
          "tree_samples_and_waited_rusage",
        ].includes(v.basis)
      : v.basis === "tree_samples")
  )
    return false;
  if (v.availability === "unavailable")
    return (
      v.value === null &&
      v.measured_jobs === 0 &&
      typeof v.reason === "string" &&
      ["no_eligible_jobs", "no_recorded_report", "not_sampled"].includes(
        v.reason,
      )
    );
  if (
    !(
      typeof v.value === "number" &&
      Number.isFinite(v.value) &&
      v.value >= 0 &&
      v.value <= Number.MAX_SAFE_INTEGER &&
      (cpu || Number.isSafeInteger(v.value))
    ) ||
    v.reason !== null ||
    v.measured_jobs === 0
  )
    return false;
  return (
    v.availability === "partial" ||
    (v.availability === "complete" && v.measured_jobs === v.eligible_jobs)
  );
}

export function isVendorResources(v: unknown): v is VendorResources {
  if (
    !object(v, [
      "from_ms",
      "to_ms",
      "groups",
      "remote_jobs",
      "active_sessions",
    ]) ||
    !integer(v.from_ms) ||
    !integer(v.to_ms) ||
    v.from_ms >= v.to_ms ||
    v.to_ms - v.from_ms > 86_400_000 ||
    !integer(v.remote_jobs) ||
    !Array.isArray(v.groups) ||
    v.groups.length > 4 ||
    !object(v.active_sessions, ["value", "availability", "reason"]) ||
    v.active_sessions.value !== null ||
    v.active_sessions.availability !== "unavailable" ||
    v.active_sessions.reason !== "session_state_not_observed"
  )
    return false;
  const seen = new Set<string>();
  return v.groups.every((g: unknown) => {
    if (
      !object(g, [
        "vendor",
        "jobs",
        "cpu_core_seconds",
        "memory_peak_bytes",
        "disk_write_bytes",
      ]) ||
      typeof g.vendor !== "string" ||
      !(
        g.vendor === "none" ||
        (VENDOR_IDS as readonly string[]).includes(g.vendor)
      ) ||
      seen.has(g.vendor) ||
      !integer(g.jobs) ||
      g.jobs === 0
    )
      return false;
    seen.add(g.vendor);
    return (
      metric(g.cpu_core_seconds, true, g.jobs) &&
      metric(g.memory_peak_bytes, false, g.jobs) &&
      metric(g.disk_write_bytes, false, g.jobs)
    );
  });
}
