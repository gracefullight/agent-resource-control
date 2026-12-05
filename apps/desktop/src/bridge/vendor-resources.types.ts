export interface VendorMetric {
  value: number | null;
  availability: "complete" | "partial" | "unavailable";
  basis: string;
  reason: string | null;
  measured_jobs: number;
  eligible_jobs: number;
}

export interface VendorResources {
  from_ms: number;
  to_ms: number;
  groups: Array<{
    vendor: string;
    jobs: number;
    cpu_core_seconds: VendorMetric;
    memory_peak_bytes: VendorMetric;
    disk_write_bytes: VendorMetric;
  }>;
  remote_jobs: number;
  active_sessions: {
    value: number | null;
    availability: "available" | "unavailable";
    reason: string | null;
  };
}
