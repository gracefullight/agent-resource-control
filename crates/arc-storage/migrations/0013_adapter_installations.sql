-- Expand-only: one row per `arcctl hooks install` trust review (R-016,
-- SRS §14.4 adapter_installations). Written only by the daemon's single
-- writer through plugins.install.v1.record; no existing object changes.
CREATE TABLE IF NOT EXISTS adapter_installations (
  id INTEGER PRIMARY KEY,
  vendor TEXT NOT NULL CHECK (length(vendor) BETWEEN 1 AND 64),
  scope TEXT NOT NULL CHECK (scope IN ('user', 'workspace')),
  settings_path TEXT NOT NULL CHECK (length(settings_path) BETWEEN 1 AND 4096),
  binary_path TEXT NOT NULL CHECK (length(binary_path) BETWEEN 1 AND 4096),
  binary_canonical_path TEXT CHECK (
    binary_canonical_path IS NULL OR length(binary_canonical_path) BETWEEN 1 AND 4096
  ),
  binary_sha256 TEXT CHECK (
    binary_sha256 IS NULL
    OR (length(binary_sha256) = 64 AND binary_sha256 NOT GLOB '*[^0-9a-f]*')
  ),
  outcome TEXT NOT NULL CHECK (outcome IN ('passed', 'refused')),
  failed_check TEXT CHECK (failed_check IS NULL OR length(failed_check) BETWEEN 1 AND 64),
  recorded_at_ms INTEGER NOT NULL CHECK (recorded_at_ms >= 0),
  CHECK (
    (outcome = 'passed' AND failed_check IS NULL
      AND binary_canonical_path IS NOT NULL AND binary_sha256 IS NOT NULL)
    OR (outcome = 'refused' AND failed_check IS NOT NULL)
  )
);
CREATE INDEX IF NOT EXISTS idx_adapter_installations_vendor_time
  ON adapter_installations(vendor, recorded_at_ms);
