import type { SavingsReport } from "@/bridge/savings.types";
import type { RecordedSection } from "@/dashboard/desktop-refresh-state";

export function SavingsPanel({
  section,
}: {
  section: RecordedSection<SavingsReport>;
}) {
  const report = section.value?.data;
  if (!report)
    return section.error ? (
      <p className="mt-4 text-sm text-muted-foreground">
        Savings unavailable on this connection.
      </p>
    ) : null;
  const estimate = report.estimate;
  return (
    <section aria-labelledby="savings-heading" className="mt-5">
      <h3 id="savings-heading" className="font-medium">
        Savings
      </h3>
      {section.stale && <p>Last known result</p>}
      {estimate.availability === "available" ? (
        <div className="mt-2 space-y-1 text-sm">
          <p>
            Performance: {estimate.label} {estimate.saved_percent.toFixed(2)}% (
            {estimate.saved_ns.toLocaleString()} ns)
          </p>
          <p>
            Sample: one ARC-off baseline and one ARC-on observation, same
            workload, declared scope and outcome.
          </p>
          <p>
            This model compares recorded runs; it does not measure a causal
            saving.
          </p>
          <p>
            Formula: (ARC-off elapsed − ARC-on elapsed) / ARC-off elapsed × 100.
          </p>
          <p>
            Basis: monotonic spawn-to-exit wall time; ARC-on includes wrapper
            and queue time.
          </p>
          <p>
            ARC-off baseline {estimate.baseline.id}:{" "}
            {estimate.baseline.elapsed_ns.toLocaleString()} ns,{" "}
            {estimate.baseline.started_at_ms}–{estimate.baseline.finished_at_ms}{" "}
            Unix ms.
          </p>
          <p>
            ARC-on observation {estimate.observation.id}:{" "}
            {estimate.observation.elapsed_ns.toLocaleString()} ns,{" "}
            {estimate.observation.started_at_ms}–
            {estimate.observation.finished_at_ms} Unix ms.
          </p>
          <p>Recorded managed job: {estimate.observation.managed_job_id}</p>
          <p className="break-all">
            Workload digest: {estimate.baseline.workload_digest}
          </p>
          <p className="break-all">
            Workload revision: {estimate.baseline.workload_revision} (read
            before and after each run)
          </p>
          <p className="break-all">
            Declared scope digest: {estimate.baseline.scope_digest}
          </p>
          <p>
            Outcome:{" "}
            {estimate.baseline.outcome.kind === "EXITED"
              ? `exit ${estimate.baseline.outcome.code}`
              : `signal ${estimate.baseline.outcome.signal}`}
          </p>
        </div>
      ) : (
        <p className="mt-2 text-sm">
          Performance: Unavailable ({estimate.reason.replaceAll("_", " ")}).
        </p>
      )}
      <p className="mt-2 text-sm">
        Storage reclaimed:{" "}
        {report.reclaimed_bytes === null
          ? "Unavailable"
          : `${report.reclaimed_label} ${report.reclaimed_bytes.toLocaleString()} bytes`}{" "}
        ({report.reclaimed_availability}; {report.reclaimed_measured_operations}{" "}
        of {report.reclaimed_eligible_operations} recorded operations,{" "}
        {report.reclaimed_from_ms}–{report.reclaimed_to_ms} Unix ms).
      </p>
    </section>
  );
}
