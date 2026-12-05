import type {
  VendorMetric,
  VendorResources,
} from "@/bridge/vendor-resources.types";
import { RecordedTime } from "@/components/recorded-time";
import type { RecordedSection } from "@/dashboard/desktop-refresh-state";
import { vendorResourcesMessages } from "@/dashboard/vendor-resources-messages";
import { message } from "@/desktop-messages";
import { intlLocale } from "@/locale/active-locale";

const m = vendorResourcesMessages;
const lookup = (table: Readonly<Record<string, string>>, id: string) =>
  table[id] ?? id;
// A partial CPU value is a lower bound on the total, so it is never rounded
// up and a tiny one is not shown as "<0.01", which would read as an upper
// bound. A complete value is the recorded total, rounded to two decimals.
export function formatCoreSeconds(metric: VendorMetric): string {
  const value = metric.value;
  if (value === null) return m.unavailable;
  if (metric.availability === "partial") {
    if (value > 0 && value < 0.01) return m.moreThanZero;
    // Multiplication can round a value just below a hundredth up to it.
    // The validated value is nonnegative and at most MAX_SAFE_INTEGER, so its
    // string for values >= 0.01 is decimal rather than exponential notation.
    const [whole, fraction = ""] = value.toString().split(".");
    return message(m.atLeast, {
      value: `${whole}.${fraction.padEnd(2, "0").slice(0, 2)}`,
    });
  }
  return value > 0 && value < 0.01
    ? m.lessThanCoreSeconds
    : message(m.coreSeconds, { value: value.toFixed(2) });
}

function Metric({
  label,
  metric,
  unit,
}: {
  label: string;
  metric: VendorMetric;
  unit: "core_seconds" | "bytes";
}) {
  const value =
    unit === "core_seconds"
      ? formatCoreSeconds(metric)
      : metric.value === null
        ? m.unavailable
        : message(m.bytes, {
            value: metric.value.toLocaleString(intlLocale()),
          });
  const detail = [
    m.availability[metric.availability],
    ...(metric.reason ? [lookup(m.reasons, metric.reason)] : []),
    message(m.eligible, {
      measured: metric.measured_jobs,
      eligible: metric.eligible_jobs,
    }),
    lookup(m.basis, metric.basis),
  ].join(" · ");
  return (
    <div>
      <dt className="text-sm text-muted-foreground">{label}</dt>
      <dd className="font-medium">{value}</dd>
      <dd className="text-xs text-muted-foreground">{detail}</dd>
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
        {m.heading}
      </h3>
      <p className="mt-1 text-xs text-muted-foreground">{m.activeSessions}</p>
      {section.error && (
        <p className="mt-1 text-sm">
          {[
            section.error.code === "unsupported" ? m.unsupported : m.failed,
            ...(section.stale ? [m.stale] : []),
          ].join(" · ")}
        </p>
      )}
      {!data && !section.error && (
        <p className="mt-1 text-sm">
          {section.loading ? m.loading : m.unavailable}
        </p>
      )}
      {data && (
        <>
          {section.stale && !section.error && (
            <p className="text-sm">{m.stale}</p>
          )}
          <div className="mt-2 text-xs text-muted-foreground">
            <p>{m.rangeHelp}</p>
            <div>
              {m.from}{" "}
              <RecordedTime label={m.rangeStart} milliseconds={data.from_ms} />
            </div>
            <div>
              {m.to}{" "}
              <RecordedTime label={m.rangeEnd} milliseconds={data.to_ms} />
            </div>
            <p>{m.sumHelp}</p>
            <p>{m.peakHelp}</p>
            <p>{message(m.remoteJobs, { count: data.remote_jobs })}</p>
          </div>
          {data.groups.length === 0 && (
            <p className="mt-3 text-sm">{m.noJobs}</p>
          )}
          {data.groups.map((group) => (
            <section
              key={group.vendor}
              className="mt-4"
              aria-label={lookup(m.vendorNames, group.vendor)}
            >
              <h4 className="text-sm font-medium">
                {message(group.jobs === 1 ? m.vendorJobsOne : m.vendorJobs, {
                  name: lookup(m.vendorNames, group.vendor),
                  count: group.jobs,
                })}
              </h4>
              <dl className="mt-2 grid gap-4 sm:grid-cols-3">
                <Metric
                  label={m.cpu}
                  metric={group.cpu_core_seconds}
                  unit="core_seconds"
                />
                <Metric
                  label={m.memoryPeak}
                  metric={group.memory_peak_bytes}
                  unit="bytes"
                />
                <Metric
                  label={m.diskWrites}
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
