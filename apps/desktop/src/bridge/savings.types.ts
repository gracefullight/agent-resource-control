export interface SavingsObservation {
  id: string;
  mode: "off" | "on";
  workload_digest: string;
  /** Content revision read before and after the run; null when unverified. */
  workload_revision: string | null;
  scope_digest: string;
  started_at_ms: number;
  finished_at_ms: number;
  elapsed_ns: number;
  outcome:
    | { kind: "EXITED"; code: number }
    | { kind: "SIGNALED"; signal: number; core_dumped: boolean };
  basis: string;
  managed_job_id: string | null;
}

export interface SavingsReport {
  estimate:
    | {
        availability: "available";
        label: "Estimated";
        baseline: SavingsObservation;
        observation: SavingsObservation;
        saved_ns: number;
        saved_percent: number;
        model_basis: string;
      }
    | { availability: "unavailable"; reason: string };
  reclaimed_bytes: number | null;
  reclaimed_label: "Measured" | null;
  reclaimed_availability: "complete" | "partial" | "unavailable";
  reclaimed_reason: string | null;
  reclaimed_measured_operations: number;
  reclaimed_eligible_operations: number;
  reclaimed_from_ms: number;
  reclaimed_to_ms: number;
}
