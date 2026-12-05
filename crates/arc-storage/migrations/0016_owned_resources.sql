-- Ownership-proven sweep kinds (expand-only): the Worktree Janitor, the
-- Agent-Owned Browser Reaper and the Process Reaper as a Sweeper kind.
-- SQLite cannot alter the 0015 CHECK on gc_operations.ledger_kind, so, as
-- migration 0014 did for vendors, the new vocabulary gets its own nullable
-- column. At most one of ledger_kind and ledger_kind_ext is set; readers use
-- COALESCE(ledger_kind, ledger_kind_ext). Process Reaper decision rows keep
-- both NULL and are never read by the ledger. Existing rows, indexes and
-- constraints stay untouched and nothing is backfilled.
ALTER TABLE gc_operations ADD COLUMN ledger_kind_ext TEXT
  CHECK(ledger_kind_ext IS NULL OR (
    ledger_kind_ext IN ('worktree','browser','process') AND ledger_kind IS NULL));
-- One owned-kind ledger row per resource, like idx_gc_ledger_resource. The
-- process kind claims its row on the Reaper's existing resource_objects row.
CREATE UNIQUE INDEX idx_gc_ledger_ext_resource
  ON gc_operations(resource_id) WHERE ledger_kind_ext IS NOT NULL;
-- The ledger and recovery reads filter on the coalesced kind.
CREATE INDEX idx_gc_ledger_any_kind_state
  ON gc_operations(COALESCE(ledger_kind, ledger_kind_ext), state)
  WHERE COALESCE(ledger_kind, ledger_kind_ext) IS NOT NULL;

-- Managed birth observations (SRS 12.4): what an ARC-tracked command created,
-- joined to its resource_objects row and the lease of its tracked session in
-- resource_leases. A row is written only for a report from the live wrapper
-- that ran the job. Allowlisted facts only: no argument or environment.
CREATE TABLE resource_births (
  id TEXT PRIMARY KEY,
  resource_id TEXT NOT NULL REFERENCES resource_objects(id),
  sweep_kind TEXT NOT NULL CHECK(sweep_kind IN ('worktree','browser','process')),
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
CREATE INDEX idx_resource_births_resource ON resource_births(resource_id, observed_at);
CREATE INDEX idx_resource_births_kind ON resource_births(sweep_kind, observed_at);
