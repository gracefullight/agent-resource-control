-- Phase 4 learning and foreground (expand-only; SRS 11.3-11.9, 15.5;
-- POL-008/009/011/012/014, TRF-022). Learned policy versions, the
-- exploration ledger, host-profile columns, learned rebuild costs and the
-- learned foreground state. No existing row, index or constraint changes
-- and nothing is backfilled. A signature_key is
-- arc_policy::learning::WorkloadSignature::key: never a path, a command, a
-- vendor or an identity. Each new table has a nullable detail_json
-- extension column (a bounded JSON object) so no lane needs a new column.
-- Host profiles are logical cores and physical memory bytes (POL-014).

-- Learned policy versions (Lane B writer; POL-012 item 2). One active row
-- per scope (a signature, or the whole host when signature_key IS NULL).
-- A rollback activates the parent and names the version it left.
CREATE TABLE policy_versions (
  id INTEGER PRIMARY KEY,
  policy_version TEXT NOT NULL CHECK(length(policy_version) BETWEEN 1 AND 64),
  parent_id INTEGER REFERENCES policy_versions(id),
  signature_key TEXT CHECK(signature_key IS NULL OR length(signature_key) BETWEEN 1 AND 256),
  learned_state_json TEXT NOT NULL CHECK(json_valid(learned_state_json)
    AND json_type(learned_state_json)='object'
    AND length(CAST(learned_state_json AS BLOB)) <= 16384),
  host_logical_cores INTEGER CHECK(host_logical_cores IS NULL OR host_logical_cores BETWEEN 1 AND 4294967295),
  host_memory_bytes INTEGER CHECK(host_memory_bytes IS NULL OR host_memory_bytes BETWEEN 1 AND 9223372036854775807),
  active INTEGER NOT NULL CHECK(active IN (0,1)),
  rolled_back_from INTEGER REFERENCES policy_versions(id),
  created_at_ms INTEGER NOT NULL CHECK(created_at_ms BETWEEN 0 AND 9007199254740991),
  detail_json TEXT CHECK(detail_json IS NULL OR (json_valid(detail_json)
    AND json_type(detail_json)='object' AND length(CAST(detail_json AS BLOB)) <= 4096)),
  CHECK((host_logical_cores IS NULL) = (host_memory_bytes IS NULL))
);
CREATE UNIQUE INDEX idx_policy_versions_active
  ON policy_versions(COALESCE(signature_key,'')) WHERE active=1;
CREATE INDEX idx_policy_versions_scope ON policy_versions(signature_key, id DESC);

-- The exploration ledger (Lane B writer; POL-011, POL-012 item 1). The
-- safe region is enforced here too: an explored window stays inside
-- [1, l0_bound] and is chosen only under Normal pressure.
CREATE TABLE policy_explorations (
  id INTEGER PRIMARY KEY,
  signature_key TEXT NOT NULL CHECK(length(signature_key) BETWEEN 1 AND 256),
  job_id TEXT CHECK(job_id IS NULL OR (length(job_id)=32 AND job_id NOT GLOB '*[^0-9a-f]*')),
  base_window INTEGER NOT NULL CHECK(base_window >= 1),
  chosen_window INTEGER CHECK(chosen_window IS NULL OR chosen_window >= 1),
  l0_bound INTEGER NOT NULL CHECK(l0_bound >= 1 AND base_window <= l0_bound
    AND (chosen_window IS NULL OR chosen_window <= l0_bound)),
  -- Generator state after this decision: 16 lowercase hex digits (u64).
  seed_state TEXT NOT NULL CHECK(length(seed_state)=16 AND seed_state NOT GLOB '*[^0-9a-f]*'),
  budget_before INTEGER NOT NULL CHECK(budget_before BETWEEN 0 AND 4294967295),
  budget_after INTEGER NOT NULL CHECK(budget_after BETWEEN 0 AND 4294967295 AND budget_after <= budget_before),
  outcome TEXT NOT NULL CHECK(outcome IN ('explored','budget_exhausted','refused')),
  refused_reason TEXT CHECK(refused_reason IS NULL OR length(refused_reason) BETWEEN 1 AND 64),
  policy_version TEXT NOT NULL CHECK(length(policy_version) BETWEEN 1 AND 64),
  pressure TEXT CHECK(pressure IS NULL OR pressure IN ('normal','warning','critical')),
  sample_count INTEGER CHECK(sample_count IS NULL OR sample_count BETWEEN 0 AND 9007199254740991),
  confidence_permille INTEGER CHECK(confidence_permille IS NULL OR confidence_permille BETWEEN 0 AND 1000),
  decided_at_ms INTEGER NOT NULL CHECK(decided_at_ms BETWEEN 0 AND 9007199254740991),
  detail_json TEXT CHECK(detail_json IS NULL OR (json_valid(detail_json)
    AND json_type(detail_json)='object' AND length(CAST(detail_json AS BLOB)) <= 4096)),
  CHECK(outcome <> 'explored' OR (chosen_window IS NOT NULL AND pressure = 'normal'
    AND budget_after < budget_before)),
  CHECK(outcome = 'explored' OR budget_after = budget_before)
);
CREATE INDEX idx_policy_explorations_signature
  ON policy_explorations(signature_key, decided_at_ms DESC, id DESC);

-- The host profile a learned row was learned on (POL-014 item 2).
ALTER TABLE policy_learning_stats ADD COLUMN host_logical_cores INTEGER
  CHECK(host_logical_cores IS NULL OR host_logical_cores BETWEEN 1 AND 4294967295);
ALTER TABLE policy_learning_stats ADD COLUMN host_memory_bytes INTEGER
  CHECK(host_memory_bytes IS NULL OR host_memory_bytes BETWEEN 1 AND 9223372036854775807);
ALTER TABLE policy_adaptive_windows ADD COLUMN host_logical_cores INTEGER
  CHECK(host_logical_cores IS NULL OR host_logical_cores BETWEEN 1 AND 4294967295);
ALTER TABLE policy_adaptive_windows ADD COLUMN host_memory_bytes INTEGER
  CHECK(host_memory_bytes IS NULL OR host_memory_bytes BETWEEN 1 AND 9223372036854775807);

-- Learned rebuild cost of a Cache GC candidate (Lane B writer; POL-009),
-- from the measured cost of the ARC-tracked jobs that produced it.
CREATE TABLE policy_rebuild_costs (
  candidate_key TEXT PRIMARY KEY CHECK(length(candidate_key) BETWEEN 1 AND 256),
  job_kind TEXT NOT NULL CHECK(length(job_kind) BETWEEN 1 AND 64),
  sample_count INTEGER NOT NULL CHECK(sample_count BETWEEN 0 AND 9007199254740991),
  estimate_cpu_millis INTEGER CHECK(estimate_cpu_millis IS NULL OR estimate_cpu_millis BETWEEN 0 AND 9007199254740991),
  estimate_wall_ms INTEGER CHECK(estimate_wall_ms IS NULL OR estimate_wall_ms BETWEEN 0 AND 9007199254740991),
  confidence_permille INTEGER NOT NULL CHECK(confidence_permille BETWEEN 0 AND 1000),
  host_logical_cores INTEGER CHECK(host_logical_cores IS NULL OR host_logical_cores BETWEEN 1 AND 4294967295),
  host_memory_bytes INTEGER CHECK(host_memory_bytes IS NULL OR host_memory_bytes BETWEEN 1 AND 9223372036854775807),
  fallback_reason TEXT CHECK(fallback_reason IS NULL OR length(fallback_reason) BETWEEN 1 AND 64),
  policy_version TEXT NOT NULL CHECK(length(policy_version) BETWEEN 1 AND 64),
  updated_at_ms INTEGER NOT NULL CHECK(updated_at_ms BETWEEN 0 AND 9007199254740991),
  detail_json TEXT CHECK(detail_json IS NULL OR (json_valid(detail_json)
    AND json_type(detail_json)='object' AND length(CAST(detail_json AS BLOB)) <= 4096))
);
CREATE INDEX idx_policy_rebuild_costs_updated ON policy_rebuild_costs(updated_at_ms DESC);

-- Learned foreground preference (Lane A writer; POL-008): the headroom kept
-- for verified foreground work, permille of the static budgets, within its
-- L0 bound. One row per scope ('host' or a class tag); no row is L0 (0).
CREATE TABLE policy_foreground_state (
  scope TEXT PRIMARY KEY CHECK(length(scope) BETWEEN 1 AND 64),
  headroom_permille INTEGER NOT NULL CHECK(headroom_permille BETWEEN 0 AND 1000),
  headroom_bound_permille INTEGER NOT NULL CHECK(headroom_bound_permille BETWEEN 0 AND 1000
    AND headroom_permille <= headroom_bound_permille),
  sample_count INTEGER NOT NULL CHECK(sample_count BETWEEN 0 AND 9007199254740991),
  wait_estimate_ms INTEGER CHECK(wait_estimate_ms IS NULL OR wait_estimate_ms BETWEEN 0 AND 9007199254740991),
  confidence_permille INTEGER NOT NULL CHECK(confidence_permille BETWEEN 0 AND 1000),
  pressure TEXT CHECK(pressure IS NULL OR pressure IN ('normal','warning','critical')),
  fallback_reason TEXT CHECK(fallback_reason IS NULL OR length(fallback_reason) BETWEEN 1 AND 64),
  policy_version TEXT NOT NULL CHECK(length(policy_version) BETWEEN 1 AND 64),
  last_step_at_ms INTEGER CHECK(last_step_at_ms IS NULL OR last_step_at_ms BETWEEN 0 AND 9007199254740991),
  host_logical_cores INTEGER CHECK(host_logical_cores IS NULL OR host_logical_cores BETWEEN 1 AND 4294967295),
  host_memory_bytes INTEGER CHECK(host_memory_bytes IS NULL OR host_memory_bytes BETWEEN 1 AND 9223372036854775807),
  updated_at_ms INTEGER NOT NULL CHECK(updated_at_ms BETWEEN 0 AND 9007199254740991),
  detail_json TEXT CHECK(detail_json IS NULL OR (json_valid(detail_json)
    AND json_type(detail_json)='object' AND length(CAST(detail_json AS BLOB)) <= 4096))
);
