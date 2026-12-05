// Phase 4 Lane C (MTR-011): text of the Meter trend chart.
import type { TrendRange } from "@/bridge/learning.types";
import {
  meterTrendMessagesKo,
  trendRangeMessagesKo,
} from "@/dashboard/meter-trend-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const TREND_RANGE_ORDER: readonly TrendRange[] = [
  "hour",
  "day",
  "week",
  "month",
];

export const trendRangeMessagesEn: Readonly<
  Record<TrendRange, { label: string; help: string }>
> = {
  hour: { label: "Hour", help: "Last hour: 60 one-minute buckets" },
  day: { label: "Day", help: "Last day: 24 one-hour buckets" },
  week: { label: "Week", help: "Last week: 7 one-day buckets" },
  month: { label: "Month", help: "Last month: 30 one-day buckets" },
};
export const trendRangeMessages = localized(
  "trendRangeMessages",
  trendRangeMessagesEn,
  trendRangeMessagesKo,
);

export const meterTrendMessagesEn = {
  heading: "Usage trend",
  rangeGroup: "Trend range",
  series:
    "CPU core-seconds per bucket (bars). A dashed mark is a bucket with no data.",
  rollupHelp:
    "Trends include recent samples and retained rollups. Buckets align to UTC and labels use local time.",
  loading: "Reading the trend…",
  unavailable: "The trend could not be read.",
  summary:
    "{range}: {filled} of {total} buckets have data; highest CPU {peak} core-seconds.",
  summaryEmpty: "{range}: no bucket has data yet.",
  tableCaption: "Usage trend by bucket",
  start: "Bucket start (local time)",
  cpu: "CPU core-seconds",
  memory: "Peak memory",
  disk: "Disk writes",
  jobs: "Jobs",
  noData: "No data",
  unknown: "Unknown",
} as const;
export const meterTrendMessages = localized(
  "meterTrendMessages",
  meterTrendMessagesEn,
  meterTrendMessagesKo,
);
