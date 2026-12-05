-- Conversation GC and Cache / Artifact GC (expand-only). SQLite cannot alter
-- the 0015 and 0016 CHECKs, so the two new ledger kinds get their own
-- nullable column. At most one of ledger_kind, ledger_kind_ext and
-- ledger_kind_gc is set; readers use the one expression of
-- arc_storage::gc_ledger::kind. Existing rows, indexes and constraints stay
-- untouched and nothing is backfilled.
ALTER TABLE gc_operations ADD COLUMN ledger_kind_gc TEXT
  CHECK(ledger_kind_gc IS NULL OR (
    ledger_kind_gc IN ('conversation','cache')
    AND ledger_kind IS NULL AND ledger_kind_ext IS NULL));
-- One ledger row per resource for the new kinds (the claim lock).
CREATE UNIQUE INDEX idx_gc_ledger_gc_resource
  ON gc_operations(resource_id) WHERE ledger_kind_gc IS NOT NULL;
-- The ledger and recovery reads filter on the coalesced kind of all three.
CREATE INDEX idx_gc_ledger_all_kind_state
  ON gc_operations(COALESCE(ledger_kind, ledger_kind_ext, ledger_kind_gc), state)
  WHERE COALESCE(ledger_kind, ledger_kind_ext, ledger_kind_gc) IS NOT NULL;

-- Managed births of the new kinds; the same columns and rules as
-- resource_births (0016), whose sweep_kind CHECK cannot be widened.
CREATE TABLE resource_births_gc (
  id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL REFERENCES resource_objects(id),
  sweep_kind TEXT NOT NULL CHECK(sweep_kind IN ('conversation','cache')),
  source TEXT NOT NULL CHECK(source IN ('exec','hook_exec','launch')),
  job_id TEXT NOT NULL,
  session_key TEXT,
  lease_id TEXT,
  ownership_level TEXT NOT NULL CHECK(ownership_level IN ('PROVEN','ATTESTED')),
  pid INTEGER CHECK(pid IS NULL OR pid BETWEEN 1 AND 2147483647),
  process_start_token TEXT,
  process_boot_id TEXT,
  uid INTEGER NOT NULL CHECK(uid BETWEEN 0 AND 4294967295),
  executable TEXT,
  exit_code INTEGER,
  evidence_json TEXT NOT NULL,
  observed_at INTEGER NOT NULL CHECK(observed_at BETWEEN 0 AND 9007199254740991),
  recorded_at INTEGER NOT NULL CHECK(recorded_at BETWEEN 0 AND 9007199254740991),
  CHECK((pid IS NULL AND process_start_token IS NULL AND process_boot_id IS NULL)
     OR (pid IS NOT NULL AND process_start_token IS NOT NULL AND process_boot_id IS NOT NULL))
);
CREATE INDEX idx_resource_births_gc_resource ON resource_births_gc(resource_id, observed_at);
CREATE INDEX idx_resource_births_gc_kind ON resource_births_gc(sweep_kind, observed_at);

-- SRS 14.4 conversation_records: metadata only. No text, no path: the
-- record's path stays in resource_objects (canonical_path) and its masked
-- form in gc_operations. session_key is the 64-hex hook session digest.
CREATE TABLE conversation_records (
  resource_id TEXT PRIMARY KEY REFERENCES resource_objects(id),
  session_key TEXT NOT NULL
    CHECK(length(session_key)=64 AND session_key NOT GLOB '*[^0-9a-f]*'),
  record_fingerprint TEXT NOT NULL CHECK(length(record_fingerprint) BETWEEN 1 AND 128),
  size_bytes INTEGER NOT NULL CHECK(size_bytes BETWEEN 0 AND 9007199254740991),
  last_activity_at INTEGER NOT NULL CHECK(last_activity_at BETWEEN 0 AND 9007199254740991),
  vendor_format_version TEXT NOT NULL CHECK(length(vendor_format_version) BETWEEN 1 AND 64)
);
CREATE INDEX idx_conversation_records_session ON conversation_records(session_key);

-- SRS 14.4 artifact_records: created_by (the ARC-tracked job), size,
-- reproducible, protection state and file identity, plus the inventory state
-- incremental rescans and the SWP-023 ranking read.
CREATE TABLE artifact_records (
  resource_id TEXT PRIMARY KEY REFERENCES resource_objects(id),
  created_by TEXT NOT NULL CHECK(length(created_by) BETWEEN 1 AND 128),
  size_bytes INTEGER NOT NULL CHECK(size_bytes BETWEEN 0 AND 9007199254740991),
  reproducible INTEGER NOT NULL CHECK(reproducible IN (0,1)),
  protection_state TEXT NOT NULL CHECK(protection_state IN ('UNPROTECTED','PROTECTED','SHARED')),
  file_identity TEXT NOT NULL CHECK(length(file_identity) BETWEEN 1 AND 128),
  catalogue_class TEXT NOT NULL CHECK(length(catalogue_class) BETWEEN 1 AND 64),
  use_count INTEGER NOT NULL DEFAULT 0 CHECK(use_count BETWEEN 0 AND 9007199254740991),
  rebuild_cost INTEGER CHECK(rebuild_cost IS NULL OR rebuild_cost BETWEEN 0 AND 9007199254740991),
  newest_mtime_at INTEGER
    CHECK(newest_mtime_at IS NULL OR newest_mtime_at BETWEEN 0 AND 9007199254740991),
  observed_at INTEGER NOT NULL CHECK(observed_at BETWEEN 0 AND 9007199254740991)
);
CREATE INDEX idx_artifact_records_protection ON artifact_records(protection_state, observed_at);
