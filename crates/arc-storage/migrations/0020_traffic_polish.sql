-- Phase 4 traffic polish (expand-only; SRS 9.11, 15.5, 18; TRF-012,
-- TRF-017, TRF-020, TRF-021, notifications.critical_pressure). The job
-- fingerprint, the coalesce link, the output spool record, the
-- exclusive-resource claims and the pressure alerts. No existing row, index
-- or constraint changes and nothing is backfilled. Job-scoped rows follow
-- their job: they are deleted with it (ON DELETE CASCADE), so job retention
-- needs no change. Never a command, argv, environment value, path of the
-- user's project or credential: digests and redacted keys only.

-- One job's identity (Lane A writer; TRF-020, TRF-021). identity_digest
-- covers argv, cwd, executable identity, environment digest and project
-- key; command_digest covers argv, cwd and project key. A NULL source tree
-- is unknown: such a job is never coalesced or superseded.
CREATE TABLE job_fingerprints (
  job_id TEXT PRIMARY KEY REFERENCES jobs(id) ON DELETE CASCADE,
  identity_digest TEXT NOT NULL CHECK(length(identity_digest)=64 AND identity_digest NOT GLOB '*[^0-9a-f]*'),
  command_digest TEXT NOT NULL CHECK(length(command_digest)=64 AND command_digest NOT GLOB '*[^0-9a-f]*'),
  tree_head TEXT CHECK(tree_head IS NULL OR (length(tree_head) IN (40,64) AND tree_head NOT GLOB '*[^0-9a-f]*')),
  tree_status_digest TEXT CHECK(tree_status_digest IS NULL
    OR (length(tree_status_digest)=64 AND tree_status_digest NOT GLOB '*[^0-9a-f]*')),
  coalescible_io INTEGER NOT NULL CHECK(coalescible_io IN (0,1)),
  recorded_at_ms INTEGER NOT NULL CHECK(recorded_at_ms BETWEEN 0 AND 9007199254740991),
  CHECK((tree_head IS NULL) = (tree_status_digest IS NULL))
);
CREATE INDEX idx_job_fingerprints_identity ON job_fingerprints(identity_digest);
CREATE INDEX idx_job_fingerprints_command ON job_fingerprints(command_digest);

-- A joiner and the running twin whose result it receives (Lane A writer;
-- TRF-020). 'joined' until resolved: 'replayed' delivered the twin's
-- result; 'fallback' ran the joiner's own command for the named cause.
CREATE TABLE job_coalesce_links (
  joiner_job_id TEXT PRIMARY KEY REFERENCES jobs(id) ON DELETE CASCADE,
  twin_job_id TEXT NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
  state TEXT NOT NULL CHECK(state IN ('joined','replayed','fallback')),
  fallback_cause TEXT CHECK(fallback_cause IS NULL
    OR fallback_cause IN ('tree_changed','spool_full','twin_crashed','restart')),
  linked_at_ms INTEGER NOT NULL CHECK(linked_at_ms BETWEEN 0 AND 9007199254740991),
  resolved_at_ms INTEGER CHECK(resolved_at_ms IS NULL OR resolved_at_ms BETWEEN linked_at_ms AND 9007199254740991),
  CHECK(joiner_job_id <> twin_job_id),
  CHECK((state = 'fallback') = (fallback_cause IS NOT NULL)),
  CHECK((state = 'joined') = (resolved_at_ms IS NULL))
);
CREATE INDEX idx_job_coalesce_links_twin ON job_coalesce_links(twin_job_id, state);

-- The bounded stdout/stderr spool of a coalescible running twin (Lane A
-- writer; TRF-020). spool_path is under the ARC data directory. An
-- overflowed spool is never replayed.
CREATE TABLE job_output_spools (
  job_id TEXT PRIMARY KEY REFERENCES jobs(id) ON DELETE CASCADE,
  spool_path TEXT NOT NULL CHECK(length(spool_path) BETWEEN 1 AND 1024),
  byte_count INTEGER NOT NULL CHECK(byte_count BETWEEN 0 AND 9007199254740991),
  overflowed INTEGER NOT NULL CHECK(overflowed IN (0,1)),
  state TEXT NOT NULL CHECK(state IN ('open','closed','discarded')),
  opened_at_ms INTEGER NOT NULL CHECK(opened_at_ms BETWEEN 0 AND 9007199254740991),
  closed_at_ms INTEGER CHECK(closed_at_ms IS NULL OR closed_at_ms BETWEEN opened_at_ms AND 9007199254740991),
  CHECK((state = 'open') = (closed_at_ms IS NULL))
);

-- Exclusive-resource claims (Lane B writer; TRF-017). key_digest is the
-- SHA-256 of '<kind>:<normalized key>'; display_key is the normalized,
-- credential-free key shown in a wait reason. Never a user or password.
CREATE TABLE job_resource_claims (
  job_id TEXT NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK(kind IN ('port','test_database','device')),
  key_digest TEXT NOT NULL CHECK(length(key_digest)=64 AND key_digest NOT GLOB '*[^0-9a-f]*'),
  display_key TEXT NOT NULL CHECK(length(display_key) BETWEEN 1 AND 256 AND instr(display_key,'@')=0),
  recorded_at_ms INTEGER NOT NULL CHECK(recorded_at_ms BETWEEN 0 AND 9007199254740991),
  PRIMARY KEY(job_id, kind, key_digest)
);
CREATE INDEX idx_job_resource_claims_key ON job_resource_claims(kind, key_digest);

-- Deduplicated pressure alerts (Lane C writer; notifications.critical_pressure).
-- One row per transition to Critical while the switch is ON; dedup_key
-- makes a retried or repeated observation of one transition a no-op.
CREATE TABLE pressure_alerts (
  id INTEGER PRIMARY KEY,
  resource TEXT NOT NULL CHECK(resource IN ('memory','disk')),
  level TEXT NOT NULL CHECK(level IN ('critical')),
  transition_at_ms INTEGER NOT NULL CHECK(transition_at_ms BETWEEN 0 AND 9007199254740991),
  cleared_at_ms INTEGER CHECK(cleared_at_ms IS NULL OR cleared_at_ms BETWEEN transition_at_ms AND 9007199254740991),
  dedup_key TEXT NOT NULL UNIQUE CHECK(length(dedup_key) BETWEEN 1 AND 128),
  recorded_at_ms INTEGER NOT NULL CHECK(recorded_at_ms BETWEEN 0 AND 9007199254740991)
);
CREATE INDEX idx_pressure_alerts_time ON pressure_alerts(transition_at_ms DESC, id DESC);
