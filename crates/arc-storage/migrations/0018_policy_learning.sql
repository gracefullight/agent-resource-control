-- Phase 4 self-tuning (expand-only; SRS 11.3-11.7, POL-002/004/005/006/007,
-- MET-028, TRF-016). Learned per-signature statistics, per-job prediction
-- errors, per-job run observations and adaptive window state, plus one
-- nullable evidence column on policy_decisions. No existing row, index or
-- constraint changes and nothing is backfilled. A signature_key is
-- arc_policy::learning::WorkloadSignature::key ('CLASS|FAMILY|<64-hex or ->|
-- os-arch'): never a path, a command, a vendor or an identity.

-- L1 cost model per signature (Lane A writer).
CREATE TABLE policy_learning_stats (
  signature_key TEXT PRIMARY KEY CHECK(length(signature_key) BETWEEN 1 AND 256),
  job_class TEXT NOT NULL CHECK(job_class IN ('BUILD','TEST','LINT','TYPECHECK')),
  tool_family TEXT NOT NULL CHECK(length(tool_family) BETWEEN 1 AND 32),
  project_key TEXT CHECK(project_key IS NULL OR
    (length(project_key)=64 AND project_key NOT GLOB '*[^0-9a-f]*')),
  os_arch TEXT NOT NULL CHECK(length(os_arch) BETWEEN 1 AND 64),
  sample_count INTEGER NOT NULL CHECK(sample_count BETWEEN 0 AND 9007199254740991),
  ewma_cpu_core_seconds REAL CHECK(ewma_cpu_core_seconds IS NULL OR ewma_cpu_core_seconds >= 0),
  ewma_peak_rss_bytes REAL CHECK(ewma_peak_rss_bytes IS NULL OR ewma_peak_rss_bytes >= 0),
  ewma_duration_ms REAL CHECK(ewma_duration_ms IS NULL OR ewma_duration_ms >= 0),
  -- Bounded peak-RSS histogram: a JSON array of bucket counts.
  rss_histogram_json TEXT NOT NULL CHECK(json_valid(rss_histogram_json)
    AND json_type(rss_histogram_json)='array'
    AND length(CAST(rss_histogram_json AS BLOB)) <= 4096),
  p95_peak_rss_bytes INTEGER CHECK(p95_peak_rss_bytes IS NULL OR p95_peak_rss_bytes >= 0),
  confidence REAL NOT NULL CHECK(confidence BETWEEN 0 AND 1),
  fallback_reason TEXT CHECK(fallback_reason IS NULL OR fallback_reason IN
    ('under_prediction_critical','failure_rate_regression','swap_growth_regression',
     'invalid_learned_policy')),
  fallback_at_ms INTEGER CHECK(fallback_at_ms IS NULL OR fallback_at_ms BETWEEN 0 AND 9007199254740991),
  policy_version TEXT NOT NULL CHECK(length(policy_version) BETWEEN 1 AND 64),
  updated_at_ms INTEGER NOT NULL CHECK(updated_at_ms BETWEEN 0 AND 9007199254740991)
);
CREATE INDEX idx_policy_learning_stats_updated ON policy_learning_stats(updated_at_ms DESC);

-- policy.prediction.error per completed job (MET-028; Lane A writer).
CREATE TABLE policy_prediction_errors (
  job_id TEXT PRIMARY KEY CHECK(length(job_id)=32 AND job_id NOT GLOB '*[^0-9a-f]*'),
  signature_key TEXT NOT NULL CHECK(length(signature_key) BETWEEN 1 AND 256),
  basis TEXT NOT NULL CHECK(basis IN ('learned','static')),
  predicted_peak_rss_bytes INTEGER CHECK(predicted_peak_rss_bytes IS NULL OR predicted_peak_rss_bytes >= 0),
  actual_peak_rss_bytes INTEGER CHECK(actual_peak_rss_bytes IS NULL OR actual_peak_rss_bytes >= 0),
  rss_error_bytes INTEGER,
  rss_error_percent REAL,
  predicted_cpu_core_seconds REAL CHECK(predicted_cpu_core_seconds IS NULL OR predicted_cpu_core_seconds >= 0),
  actual_cpu_core_seconds REAL CHECK(actual_cpu_core_seconds IS NULL OR actual_cpu_core_seconds >= 0),
  cpu_error_percent REAL,
  policy_version TEXT NOT NULL CHECK(length(policy_version) BETWEEN 1 AND 64),
  recorded_at_ms INTEGER NOT NULL CHECK(recorded_at_ms BETWEEN 0 AND 9007199254740991)
);
CREATE INDEX idx_policy_prediction_errors_signature
  ON policy_prediction_errors(signature_key, recorded_at_ms DESC);

-- Host and overlap observations of one running job, from the running-job
-- sample hook (Lane B writer; TRF-011, POL-007, AT-POL-01).
CREATE TABLE policy_job_observations (
  job_id TEXT PRIMARY KEY CHECK(length(job_id)=32 AND job_id NOT GLOB '*[^0-9a-f]*'),
  signature_key TEXT NOT NULL CHECK(length(signature_key) BETWEEN 1 AND 256),
  samples INTEGER NOT NULL CHECK(samples BETWEEN 0 AND 9007199254740991),
  first_swap_used_bytes INTEGER CHECK(first_swap_used_bytes IS NULL OR first_swap_used_bytes >= 0),
  max_swap_used_bytes INTEGER CHECK(max_swap_used_bytes IS NULL OR max_swap_used_bytes >= 0),
  max_pressure TEXT CHECK(max_pressure IS NULL OR max_pressure IN ('normal','warning','critical')),
  max_overlap INTEGER NOT NULL CHECK(max_overlap BETWEEN 0 AND 2147483647),
  updated_at_ms INTEGER NOT NULL CHECK(updated_at_ms BETWEEN 0 AND 9007199254740991)
);

-- Adaptive Execution Window per signature (Lane B writer; POL-005, POL-007).
CREATE TABLE policy_adaptive_windows (
  signature_key TEXT PRIMARY KEY CHECK(length(signature_key) BETWEEN 1 AND 256),
  job_class TEXT NOT NULL CHECK(job_class IN ('BUILD','TEST','LINT','TYPECHECK')),
  window_size INTEGER NOT NULL CHECK(window_size >= 1),
  l0_bound INTEGER NOT NULL CHECK(l0_bound >= 1 AND window_size <= l0_bound),
  version INTEGER NOT NULL CHECK(version BETWEEN 1 AND 9007199254740991),
  previous_window INTEGER CHECK(previous_window IS NULL OR previous_window >= 1),
  previous_failure_rate REAL CHECK(previous_failure_rate IS NULL OR previous_failure_rate BETWEEN 0 AND 1),
  previous_swap_growth_bytes INTEGER,
  recent_failure_rate REAL CHECK(recent_failure_rate IS NULL OR recent_failure_rate BETWEEN 0 AND 1),
  recent_swap_growth_bytes INTEGER,
  pending_direction TEXT CHECK(pending_direction IS NULL OR pending_direction IN ('shrink','grow')),
  pending_count INTEGER NOT NULL DEFAULT 0 CHECK(pending_count >= 0),
  last_reason TEXT CHECK(last_reason IS NULL OR last_reason IN ('window_shrunk','window_grown','fallback_l0')),
  fallback_reason TEXT CHECK(fallback_reason IS NULL OR fallback_reason IN
    ('under_prediction_critical','failure_rate_regression','swap_growth_regression',
     'invalid_learned_policy')),
  last_change_at_ms INTEGER CHECK(last_change_at_ms IS NULL OR last_change_at_ms BETWEEN 0 AND 9007199254740991),
  policy_version TEXT NOT NULL CHECK(length(policy_version) BETWEEN 1 AND 64),
  updated_at_ms INTEGER NOT NULL CHECK(updated_at_ms BETWEEN 0 AND 9007199254740991)
);

-- The measured evidence of a learned decision (MTR-013, POL-004):
-- arc_policy::learning::LearnedEvidence. NULL for every other decision.
ALTER TABLE policy_decisions ADD COLUMN learned_evidence_json TEXT
  CHECK(learned_evidence_json IS NULL OR (json_valid(learned_evidence_json)
    AND length(CAST(learned_evidence_json AS BLOB)) <= 4096));
