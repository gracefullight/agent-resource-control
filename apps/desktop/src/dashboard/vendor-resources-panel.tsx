import type {
  VendorMetric,
  VendorResources,
} from "@/bridge/vendor-resources.types";
import { RecordedTime } from "@/components/recorded-time";
import type { RecordedSection } from "@/dashboard/desktop-refresh-state";

const names: Record<string, string> = {
  "claude-code": "Claude Code",
  codex: "Codex",
  cursor: "Cursor",
  antigravity: "Antigravity",
  "grok-build": "Grok Build",
  kiro: "Kiro",
  "qwen-code": "Qwen Code",
  "deepseek-harness": "DeepSeek Harness",
  pi: "Pi",
  "command-code": "Command Code",
  opencode: "OpenCode",
  none: "No vendor attribution",
};
const basis: Record<string, string> = {
  tree_samples: "process-tree samples",
  waited_rusage: "waited process usage",
  tree_samples_and_waited_rusage:
    "process-tree samples and waited process usage",
};
const unavailableReason: Record<string, string> = {
  no_eligible_jobs: "no eligible jobs",
  no_recorded_report: "no report recorded",
  not_sampled: "no samples recorded",
};
// A partial CPU value is a lower bound on the total, so it is never rounded
// up and a tiny one is not shown as "<0.01", which would read as an upper
// bound. A complete value is the recorded total, rounded to two decimals.
export function formatCoreSeconds(metric: VendorMetric): string {
  const value = metric.value;
  if (value === null) return "Unavailable";
  if (metric.availability === "partial") {
    if (value > 0 && value < 0.01) return "More than 0 core·s";
    // Multiplication can round a value just below a hundredth up to it.
    // The validated value is nonnegative and at most MAX_SAFE_INTEGER, so its
    // string for values >= 0.01 is decimal rather than exponential notation.
    const [whole, fraction = ""] = value.toString().split(".");
    return `At least ${whole}.${fraction.padEnd(2, "0").slice(0, 2)} core·s`;
  }
  return value > 0 && value < 0.01
    ? "<0.01 core·s"
    : `${value.toFixed(2)} core·s`;
}

function Metric({
  label,
  metric,
  unit,
}: {
  label: string;
  metric: VendorMetric;
  unit: string;
}) {
  const value =
    unit === "core·s"
      ? formatCoreSeconds(metric)
      : metric.value === null
        ? "Unavailable"
        : `${metric.value.toLocaleString("en-US")} ${unit}`;
  return (
    <div>
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="font-medium">{value}</dd>
      <dd className="text-xs text-muted-foreground">
        {metric.availability === "partial"
          ? "Partial · lower bound"
          : metric.availability === "complete"
            ? "Complete"
            : "Unavailable"}
        {metric.reason ? ` · ${unavailableReason[metric.reason]}` : ""}
        {` · ${metric.measured_jobs} of ${metric.eligible_jobs} eligible jobs · ${basis[metric.basis]}`}
      </dd>
    </div>
  );
}

export function VendorResourcesPanel({
  section,
}: {
  section: RecordedSection<VendorResources>;
}) {
  const data = section.value?.data;
  return (
    <section aria-labelledby="vendor-resources-heading" className="mt-5">
      <h3 id="vendor-resources-heading" className="font-medium">
        Local resource use by vendor
      </h3>
      <p className="mt-1 text-xs text-muted-foreground">
        Active sessions: Unavailable · session state was not observed
      </p>
      {section.error && (
        <p className="mt-1 text-sm">
          {section.error.code === "unsupported"
            ? "Unavailable on this daemon"
            : "Vendor resource use unavailable"}
          {section.stale ? " · Stale" : ""}
        </p>
      )}
      {!data && !section.error && (
        <p className="mt-1 text-sm">
          {section.loading ? "Loading" : "Unavailable"}
        </p>
      )}
      {data && (
        <>
          {section.stale && !section.error && <p className="text-sm">Stale</p>}
          <div className="mt-2 text-xs text-muted-foreground">
            <p>
              Jobs registered in this range (start inclusive, end exclusive):
            </p>
            <div>
              From{" "}
              <RecordedTime
                label="Vendor usage range start"
                milliseconds={data.from_ms}
              />
            </div>
            <div>
              To{" "}
              <RecordedTime
                label="Vendor usage range end"
                milliseconds={data.to_ms}
              />
            </div>
            <p>
              CPU and writes sum canonical root jobs; nested jobs are counted
              without adding their usage again. Remote jobs are excluded.
            </p>
            <p>
              Sampled peak memory is the largest per-job peak, not a concurrent
              total.
            </p>
            <p>Remote jobs excluded: {data.remote_jobs}</p>
          </div>
          {data.groups.length === 0 && (
            <p className="mt-3 text-sm">
              No local jobs recorded in this range.
            </p>
          )}
          {data.groups.map((group) => (
            <section
              key={group.vendor}
              className="mt-4"
              aria-label={names[group.vendor]}
            >
              <h4 className="text-sm font-medium">
                {names[group.vendor]} · {group.jobs}{" "}
                {group.jobs === 1 ? "job" : "jobs"}
              </h4>
              <dl className="mt-2 grid gap-4 sm:grid-cols-3">
                <Metric
                  label="CPU"
                  metric={group.cpu_core_seconds}
                  unit="core·s"
                />
                <Metric
                  label="Sampled peak memory"
                  metric={group.memory_peak_bytes}
                  unit="bytes"
                />
                <Metric
                  label="Cumulative disk writes"
                  metric={group.disk_write_bytes}
                  unit="bytes"
                />
              </dl>
            </section>
          ))}
        </>
      )}
    </section>
  );
}
