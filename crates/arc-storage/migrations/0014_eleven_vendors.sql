-- Expand-only vendor catalogue widening (claude-code, codex, cursor plus
-- antigravity, grok-build, kiro, qwen-code, deepseek-harness, pi,
-- command-code, opencode). SQLite cannot alter a CHECK in place, and `jobs`
-- is the parent of eight foreign keys, so it is not rebuilt: as migration
-- 0011 did for Codex, the new vocabulary gets its own nullable column. At
-- most one of vendor, vendor_codex and vendor_ext is set by the application
-- in the job transaction; the three are read together with COALESCE. Existing
-- rows and constraints stay untouched and nothing is backfilled.
ALTER TABLE jobs ADD COLUMN vendor_ext TEXT
  CHECK(vendor_ext IS NULL OR (
    vendor_ext IN ('antigravity','grok-build','kiro','qwen-code','deepseek-harness',
                   'pi','command-code','opencode')
    AND vendor IS NULL AND vendor_codex IS NULL));
