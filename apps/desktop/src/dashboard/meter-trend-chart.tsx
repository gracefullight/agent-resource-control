// Phase 4 Lane C (MTR-011): the inline SVG trend chart (no chart library)
// with a visually hidden table alternative. One series, CPU core-seconds
// per bucket, drawn as bars; a bucket without data is a dashed baseline
// mark and "No data" in the table, never a zero bar. Nothing animates.
import type { TrendResult } from "@/bridge/learning.types";
import type { TimeFormat } from "@/components/recorded-time";
import {
  meterTrendMessages as m,
  trendRangeMessages,
} from "@/dashboard/meter-trend-messages";
import { message } from "@/desktop-messages";
import { intlLocale } from "@/locale/active-locale";
import { formatReclaimedBytes } from "@/sweeper/format-reclaimed-bytes";

const WIDTH = 600;
const HEIGHT = 160;
const GAP = 2;

export function bucketLabel(
  startMs: number,
  trend: TrendResult,
  format: TimeFormat,
): string {
  const options: Intl.DateTimeFormatOptions =
    trend.granularity === "day"
      ? { dateStyle: "medium" }
      : trend.granularity === "hour"
        ? { dateStyle: "short", timeStyle: "short" }
        : { timeStyle: "short" };
  return new Intl.DateTimeFormat(format.locale ?? intlLocale(), {
    ...options,
    ...(format.timeZone ? { timeZone: format.timeZone } : {}),
  }).format(startMs);
}

export function trendSummary(trend: TrendResult): string {
  const range = trendRangeMessages[trend.query.range].label;
  const filled = trend.buckets.filter((b) => b.job_count !== null);
  const cpu = filled
    .map((b) => b.cpu_core_seconds)
    .filter((v): v is number => v !== null);
  if (filled.length === 0) return message(m.summaryEmpty, { range });
  return message(m.summary, {
    range,
    filled: filled.length,
    total: trend.buckets.length,
    peak: cpu.length ? Math.max(...cpu).toFixed(1) : m.unknown,
  });
}

export function MeterTrendChart({
  trend,
  ...format
}: TimeFormat & { trend: TrendResult }) {
  const peak = Math.max(
    0,
    ...trend.buckets.map((b) => b.cpu_core_seconds ?? 0),
  );
  const slot = WIDTH / trend.buckets.length;
  const summary = trendSummary(trend);
  return (
    <figure className="grid gap-2">
      <svg
        role="img"
        aria-label={summary}
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        preserveAspectRatio="none"
        className="h-40 w-full text-primary"
        data-buckets={trend.buckets.length}
      >
        <line
          x1={0}
          x2={WIDTH}
          y1={HEIGHT - 0.5}
          y2={HEIGHT - 0.5}
          className="stroke-border"
          strokeWidth={1}
        />
        {trend.buckets.map((bucket, i) => {
          const x = i * slot + GAP / 2;
          const width = Math.max(slot - GAP, 1);
          if (bucket.job_count === null || bucket.cpu_core_seconds === null)
            return (
              <line
                key={bucket.start_ms}
                data-gap="true"
                x1={x}
                x2={x + width}
                y1={HEIGHT - 3}
                y2={HEIGHT - 3}
                stroke="currentColor"
                strokeOpacity={0.65}
                strokeDasharray="3 3"
                strokeWidth={2}
              />
            );
          const height =
            peak > 0 ? (bucket.cpu_core_seconds / peak) * (HEIGHT - 8) : 0;
          return (
            <rect
              key={bucket.start_ms}
              data-bar="true"
              x={x}
              y={HEIGHT - height}
              width={width}
              height={height}
              fill="currentColor"
            />
          );
        })}
      </svg>
      <figcaption className="text-xs text-muted-foreground">
        {m.series}
      </figcaption>
      <table className="sr-only">
        <caption>{m.tableCaption}</caption>
        <thead>
          <tr>
            <th scope="col">{m.start}</th>
            <th scope="col">{m.cpu}</th>
            <th scope="col">{m.memory}</th>
            <th scope="col">{m.disk}</th>
            <th scope="col">{m.jobs}</th>
          </tr>
        </thead>
        <tbody>
          {trend.buckets.map((bucket) => (
            <tr key={bucket.start_ms} data-start={bucket.start_ms}>
              <th scope="row">{bucketLabel(bucket.start_ms, trend, format)}</th>
              {bucket.job_count === null ? (
                <td colSpan={4}>{m.noData}</td>
              ) : (
                <>
                  <td>{bucket.cpu_core_seconds?.toFixed(1) ?? m.unknown}</td>
                  <td>
                    {bucket.peak_rss_bytes === null
                      ? m.unknown
                      : formatReclaimedBytes(bucket.peak_rss_bytes)}
                  </td>
                  <td>
                    {bucket.disk_write_bytes === null
                      ? m.unknown
                      : formatReclaimedBytes(bucket.disk_write_bytes)}
                  </td>
                  <td>{bucket.job_count}</td>
                </>
              )}
            </tr>
          ))}
        </tbody>
      </table>
    </figure>
  );
}
