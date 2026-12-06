-- Phase 4 closeout (expand-only; SRS MET-029, G-04 item 1): the proxy
-- interactive probe's latency samples, one row per completed wake of one
-- arm of one `arcctl bench responsiveness` run. No existing row, index or
-- constraint changes and nothing is backfilled. latency_ms is the measured
-- delay from the requested to the actual completion (monotonic clock); the
-- two wall-clock times are recorded as observed and never cross-checked, so
-- a stepped clock cannot refuse a sample. Rows expire through the daemon's
-- retention pass (arc_storage::responsiveness::expire). Never a command,
-- argv, environment value, path or credential. Per-arm summaries are audit
-- rows (event meter.responsiveness.arm), not a table here.
CREATE TABLE responsiveness_samples (
  run_id TEXT NOT NULL CHECK(length(run_id) BETWEEN 1 AND 64 AND run_id NOT GLOB '*[^0-9a-z-]*'),
  arm TEXT NOT NULL CHECK(arm IN ('off','on')),
  sample_index INTEGER NOT NULL CHECK(sample_index BETWEEN 0 AND 1048575),
  requested_at_ms INTEGER NOT NULL CHECK(requested_at_ms BETWEEN 0 AND 9007199254740991),
  completed_at_ms INTEGER NOT NULL CHECK(completed_at_ms BETWEEN 0 AND 9007199254740991),
  latency_ms REAL NOT NULL CHECK(latency_ms >= 0 AND latency_ms <= 9007199254740991),
  recorded_at_ms INTEGER NOT NULL CHECK(recorded_at_ms BETWEEN 0 AND 9007199254740991),
  PRIMARY KEY(run_id, arm, sample_index)
);
CREATE INDEX idx_responsiveness_samples_recorded ON responsiveness_samples(recorded_at_ms);
