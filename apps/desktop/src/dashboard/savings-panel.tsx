import type { SavingsReport } from "@/bridge/savings.types";
import type { RecordedSection } from "@/dashboard/desktop-refresh-state";
import { savingsMessages as m } from "@/dashboard/savings-messages";
import { message } from "@/desktop-messages";
import { intlLocale } from "@/locale/active-locale";

export function SavingsPanel({
  section,
}: {
  section: RecordedSection<SavingsReport>;
}) {
  const report = section.value?.data;
  if (!report)
    return section.error ? (
      <p className="mt-4 text-sm text-muted-foreground">
        {m.unavailableConnection}
      </p>
    ) : null;
  const estimate = report.estimate;
  const number = (value: number) => value.toLocaleString(intlLocale());
  const range = (from: number, to: number) => ({ start: from, end: to });
  return (
    <section aria-labelledby="savings-heading" className="mt-5">
      <h3 id="savings-heading" className="font-medium">
        {m.heading}
      </h3>
      {section.stale && <p>{m.lastKnown}</p>}
      {estimate.availability === "available" ? (
        <div className="mt-2 space-y-1 text-sm">
          <p>
            {message(m.performance, {
              label: m.estimateLabels[estimate.label],
              percent: estimate.saved_percent.toFixed(2),
              ns: number(estimate.saved_ns),
            })}
          </p>
          <p>{m.sample}</p>
          <p>{m.model}</p>
          <p>{m.formula}</p>
          <p>{m.basis}</p>
          <p>
            {message(m.baseline, {
              id: estimate.baseline.id,
              elapsed: number(estimate.baseline.elapsed_ns),
              ...range(
                estimate.baseline.started_at_ms,
                estimate.baseline.finished_at_ms,
              ),
            })}
          </p>
          <p>
            {message(m.observation, {
              id: estimate.observation.id,
              elapsed: number(estimate.observation.elapsed_ns),
              ...range(
                estimate.observation.started_at_ms,
                estimate.observation.finished_at_ms,
              ),
            })}
          </p>
          <p>
            {message(m.managedJob, {
              id: estimate.observation.managed_job_id ?? m.unavailable,
            })}
          </p>
          <p className="break-all">
            {message(m.workloadDigest, {
              digest: estimate.baseline.workload_digest,
            })}
          </p>
          <p className="break-all">
            {message(m.workloadRevision, {
              revision: estimate.baseline.workload_revision ?? m.unavailable,
            })}
          </p>
          <p className="break-all">
            {message(m.scopeDigest, { digest: estimate.baseline.scope_digest })}
          </p>
          <p>
            {estimate.baseline.outcome.kind === "EXITED"
              ? message(m.outcomeExit, { code: estimate.baseline.outcome.code })
              : message(m.outcomeSignal, {
                  signal: estimate.baseline.outcome.signal,
                })}
          </p>
        </div>
      ) : (
        <p className="mt-2 text-sm">
          {message(m.performanceUnavailable, {
            reason:
              m.reasons[estimate.reason as keyof typeof m.reasons] ??
              estimate.reason.replaceAll("_", " "),
          })}
        </p>
      )}
      <p className="mt-2 text-sm">
        {message(m.reclaimed, {
          value:
            report.reclaimed_bytes === null || report.reclaimed_label === null
              ? m.unavailable
              : message(m.reclaimedValue, {
                  label: m.reclaimedLabels[report.reclaimed_label],
                  bytes: number(report.reclaimed_bytes),
                }),
          availability: m.reclaimedAvailability[report.reclaimed_availability],
          measured: report.reclaimed_measured_operations,
          eligible: report.reclaimed_eligible_operations,
          from: report.reclaimed_from_ms,
          to: report.reclaimed_to_ms,
        })}
      </p>
    </section>
  );
}
