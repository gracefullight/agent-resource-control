// Phase 4 learning and foreground, Lane C: text of the Meter learning
// effect (MTR-017 jobs per core-hour, MTR-016 Estimated savings, POL-013
// before/after table). Neutral wording only: nothing here claims an
// improvement, and the estimate is never called measured.
import type { EffectMetric, EstimateQuantity } from "@/bridge/learning.types";
import {
  effectMetricMessagesKo,
  estimateQuantityMessagesKo,
  estimateUnavailableMessagesKo,
  learningEffectMessagesKo,
} from "@/dashboard/learning-effect-messages.ko";
import { localized } from "@/locale/localized-catalog";

export const learningEffectMessagesEn = {
  heading: "Learning effect",
  loading: "Reading the learning effect…",
  unavailable: "The learning effect could not be read.",
  noData: "No data",
  coreHoursHeading: "Completed jobs per CPU core-hour",
  coreHoursWindow: "Last 24 hours (UTC-aligned hours)",
  coreHoursValue: "{value} jobs per core-hour",
  coreHoursBasis:
    "{measured} measured of {completed} completed jobs; {hours} CPU core-hours.",
  coreHoursNoCpu:
    "{measured} measured of {completed} completed jobs; no CPU core-hours recorded.",
  estimateHeading: "Estimated from learned model",
  notMeasured: "Not a measured saving",
  estimateUnavailable: "Unavailable ({reason})",
  estimateValue: "{quantity}: static L0 {staticL0} · learned {learned}",
  estimateValueUnknown: "Unknown",
  estimateCores: "{value} cores",
  basisSamples: "Learned samples: {count}",
  basisConfidence: "Confidence: {percent}%",
  basisVersion: "Policy version: {version}",
  basisVersionNone: "Policy version: none recorded",
  basisInputs:
    "Inputs: {decisions} recorded admission decisions, {signatures} learned workload signatures, compared with static policy {policy}.",
  basisWindow: "Decision window (Unix ms): {start}–{end}",
  tableHeading: "Recorded metrics before and after learning",
  tableHelp:
    "Each cell is a recorded value with its sample count. The table states what was recorded; it does not compare runs of the same workload.",
  metricColumn: "Metric",
  beforeColumn: "Before learning",
  afterColumn: "After learning",
  samples: "{count} samples",
  captionActivation: "Split at the recorded learning activation, {time}.",
  captionVersion:
    "Split at the first recorded learned policy version {id}, {time}.",
  captionNone:
    "No learning activation or learned policy version is recorded, so no split exists.",
  activeVersion: "Active learned policy version: {id}.",
  activeVersionRolledBack:
    "Active learned policy version: {id} (rolled back from {from}).",
  activeVersionNone: "No learned policy version is active.",
} as const;
export const learningEffectMessages = localized(
  "learningEffectMessages",
  learningEffectMessagesEn,
  learningEffectMessagesKo,
);

export const effectMetricMessagesEn: Readonly<
  Record<EffectMetric, { label: string; unit: string }>
> = {
  prediction_error_percent: {
    label: "Prediction error (mean absolute)",
    unit: "%",
  },
  jobs_per_core_hour: { label: "Jobs per CPU core-hour", unit: "" },
  pressure_events: { label: "Memory pressure events", unit: "" },
  swap_events: { label: "Jobs with swap growth", unit: "" },
  queue_wait_ms: { label: "Queue wait (mean)", unit: "ms" },
};
export const effectMetricMessages = localized(
  "effectMetricMessages",
  effectMetricMessagesEn,
  effectMetricMessagesKo,
);

export const estimateQuantityMessagesEn: Readonly<
  Record<EstimateQuantity, string>
> = {
  queue_wait_ms: "Queue wait per admitted job",
  reserved_memory_bytes: "Reserved memory per admitted job",
  reserved_cpu_millis: "Reserved CPU per admitted job",
};
export const estimateQuantityMessages = localized(
  "estimateQuantityMessages",
  estimateQuantityMessagesEn,
  estimateQuantityMessagesKo,
);

// Reasons the daemon serves for an unavailable estimate
// (arc_storage::learning::estimate). An unknown reason is shown verbatim
// with underscores as spaces.
export const estimateUnavailableMessagesEn: Readonly<Record<string, string>> = {
  no_recorded_decisions: "no recorded learned admission decisions",
  no_learned_samples: "no learned samples for the recorded decisions",
};
export const estimateUnavailableMessages = localized(
  "estimateUnavailableMessages",
  estimateUnavailableMessagesEn,
  estimateUnavailableMessagesKo,
);
