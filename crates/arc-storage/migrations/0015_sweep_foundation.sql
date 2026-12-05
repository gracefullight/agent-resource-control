-- Phase 3 sweep foundation (expand-only). The shared GC ledger (SRS 12.11)
-- reuses `resource_objects` (its unique (resource_type, resource_identity)
-- index stays the claim lock) and `gc_operations`. Rows written by the
-- Process Reaper keep ledger_kind NULL and are never read by the ledger; a
-- ledger row names its lane kind ('project' or 'docker'). Every new column is
-- nullable or defaulted, so existing rows and writers are unchanged.
ALTER TABLE gc_operations ADD COLUMN ledger_kind TEXT
  CHECK(ledger_kind IS NULL OR ledger_kind IN ('project','docker'));
ALTER TABLE gc_operations ADD COLUMN attempt_count INTEGER NOT NULL DEFAULT 0
  CHECK(attempt_count >= 0);
ALTER TABLE gc_operations ADD COLUMN next_attempt_at INTEGER;
ALTER TABLE gc_operations ADD COLUMN updated_at INTEGER;
ALTER TABLE gc_operations ADD COLUMN catalogue_class TEXT;
ALTER TABLE gc_operations ADD COLUMN masked_path TEXT;
ALTER TABLE gc_operations ADD COLUMN last_activity_at INTEGER;
ALTER TABLE gc_operations ADD COLUMN last_activity_evidence TEXT;
ALTER TABLE gc_operations ADD COLUMN estimated INTEGER NOT NULL DEFAULT 0
  CHECK(estimated IN (0,1));
ALTER TABLE gc_operations ADD COLUMN estimated_bytes INTEGER;
ALTER TABLE gc_operations ADD COLUMN protection_reason TEXT;
-- One ledger row per resource: a second claim of the same resource
-- identity cannot exist, whatever its state.
CREATE UNIQUE INDEX idx_gc_ledger_resource
  ON gc_operations(resource_id) WHERE ledger_kind IS NOT NULL;
CREATE INDEX idx_gc_ledger_kind_state
  ON gc_operations(ledger_kind, state) WHERE ledger_kind IS NOT NULL;

-- User-registered project roots (SRS 12.14, SWP-026). The canonical path and
-- its (device, inode) identity are recorded at registration.
CREATE TABLE project_roots (
  id TEXT PRIMARY KEY,
  canonical_path TEXT NOT NULL UNIQUE,
  device INTEGER NOT NULL,
  inode INTEGER NOT NULL,
  state TEXT NOT NULL CHECK(state IN ('ACTIVE','PAUSED')),
  registered_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  last_scan_at INTEGER,
  next_scan_at INTEGER
);

-- Daemon-only offline queue of anonymous usage events (SRS 17.5, ADR-017):
-- an event name plus aggregate properties. Bounded by the application.
CREATE TABLE telemetry_queue (
  id INTEGER PRIMARY KEY,
  event_name TEXT NOT NULL,
  props_json TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

-- The random install id, persisted by the daemon (one row at most).
CREATE TABLE telemetry_install (
  singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
  install_id TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
