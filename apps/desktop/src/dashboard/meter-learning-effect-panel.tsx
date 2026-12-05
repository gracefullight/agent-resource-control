// Phase 4 learning and foreground, Lane C: the Meter view's learning
// effect, read through the registered meter_jobs_per_core_hour (MTR-017)
// and meter_learning_effect (POL-013, MTR-016) commands while the Dashboard
// is open. It renders below the measured Savings panel: completed jobs per
// CPU core-hour over the last day ("No data" when null), the Estimated
// savings subsection and the before/after table. Reads go through the
// shared bridge read queue; a failed read is announced politely (the
// Meter's own status stays the only status role in the Metrics section),
// never drawn as 0.
import { useContext, useEffect, useId, useState } from "react";
import { BridgeReadQueueContext } from "@/bridge/bridge-read-queue";
import type { JobsPerCoreHour, LearningEffect } from "@/bridge/learning.types";
import {
  type LearningEffectClient,
  learningEffectClient,
} from "@/bridge/learning-effect-client";
import type { TimeFormat } from "@/components/recorded-time";
import { LearningBeforeAfterTable } from "@/dashboard/learning-before-after-table";
import { learningEffectMessages as m } from "@/dashboard/learning-effect-messages";
import { LearningSavingsEstimate } from "@/dashboard/learning-savings-estimate";
import { message } from "@/desktop-messages";

type Read<T> =
  | { phase: "loading"; value: T | null }
  | { phase: "ready"; value: T }
  | { phase: "failed"; value: T | null };

function useOpenRead<T>(
  open: boolean,
  request: () => Promise<{ data: T }>,
  key: unknown,
): Read<T> {
  const reads = useContext(BridgeReadQueueContext);
  const [state, setState] = useState<Read<T>>({
    phase: "loading",
    value: null,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: key names the request
  useEffect(() => {
    if (!open) return;
    let current = true;
    setState((previous) => ({ phase: "loading", value: previous.value }));
    void reads
      .retry(request, () => current)
      .then(
        (reply) => {
          if (current && reply) setState({ phase: "ready", value: reply.data });
        },
        () => {
          if (current)
            setState((previous) => ({
              phase: "failed",
              value: previous.value,
            }));
        },
      );
    return () => {
      current = false;
    };
  }, [open, reads, key]);
  return state;
}

export function JobsPerCoreHourLine({ read }: { read: JobsPerCoreHour }) {
  const basis =
    read.cpu_core_hours === null
      ? message(m.coreHoursNoCpu, {
          measured: read.measured_jobs,
          completed: read.completed_jobs,
        })
      : message(m.coreHoursBasis, {
          measured: read.measured_jobs,
          completed: read.completed_jobs,
          hours: read.cpu_core_hours.toFixed(2),
        });
  return (
    <div className="space-y-1 text-sm">
      <p data-jobs-per-core-hour>
        {read.jobs_per_core_hour === null
          ? m.noData
          : message(m.coreHoursValue, {
              value: read.jobs_per_core_hour.toFixed(2),
            })}
      </p>
      <p className="text-xs text-muted-foreground">{basis}</p>
    </div>
  );
}

export interface MeterLearningEffectPanelProps extends TimeFormat {
  client?: LearningEffectClient;
  open: boolean;
  // Unix milliseconds of the core-hour window end (default: the wall clock).
  now?: () => number;
}

export function MeterLearningEffectPanel({
  client = learningEffectClient,
  open,
  now = Date.now,
  ...format
}: MeterLearningEffectPanelProps) {
  const titleId = useId();
  const coreHoursId = useId();
  const coreHours = useOpenRead<JobsPerCoreHour>(
    open,
    () => client.jobsPerCoreHour({ range: "day", end_ms: Math.floor(now()) }),
    client,
  );
  const effect = useOpenRead<LearningEffect>(
    open,
    () => client.learningEffect(),
    client,
  );
  const failed = coreHours.phase === "failed" || effect.phase === "failed";
  const loading = coreHours.phase === "loading" || effect.phase === "loading";
  return (
    <section aria-labelledby={titleId} aria-busy={loading} className="mt-5">
      <h3 id={titleId} className="font-medium">
        {m.heading}
      </h3>
      {failed && (
        <p aria-live="polite" className="mt-1 text-sm text-destructive">
          {m.unavailable}
        </p>
      )}
      {loading && !coreHours.value && !effect.value && (
        <p className="mt-1 text-sm">{m.loading}</p>
      )}
      <section aria-labelledby={coreHoursId} className="mt-3 space-y-1">
        <h4 id={coreHoursId} className="text-sm font-medium">
          {m.coreHoursHeading}
        </h4>
        <p className="text-xs text-muted-foreground">{m.coreHoursWindow}</p>
        {coreHours.value ? (
          <JobsPerCoreHourLine read={coreHours.value} />
        ) : (
          <p className="text-sm">{m.noData}</p>
        )}
      </section>
      {effect.value && (
        <>
          <LearningSavingsEstimate estimate={effect.value.savings_estimate} />
          <LearningBeforeAfterTable
            beforeAfter={effect.value.before_after}
            {...format}
          />
        </>
      )}
    </section>
  );
}
