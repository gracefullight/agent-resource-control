-- Switch catalogue (expand-only; SRS 15.4 L2120 "GC 성공: 조용히 Counter
-- 업데이트; 알림 ON인 경우 요약 표시", SRS 15.5 notifications.cleanup):
-- deduplicated cleanup summaries, one per GC pass with at least one
-- VERIFIED delete while notifications.cleanup is ON (Lane C writer). A new
-- table only: no existing row, index or constraint changes, nothing is
-- backfilled. counts_json is a JSON object of arc_ipc::sweep::SweepKind
-- (snake_case) to a positive count of verified deletes; bytes_basis says
-- whether reclaimed_bytes was measured or is a labelled estimate. dedup_key
-- makes a retried record of one pass a no-op.
CREATE TABLE cleanup_summaries (
  id INTEGER PRIMARY KEY,
  dedup_key TEXT NOT NULL UNIQUE CHECK(length(dedup_key) BETWEEN 1 AND 128),
  recorded_at_ms INTEGER NOT NULL CHECK(recorded_at_ms BETWEEN 0 AND 9007199254740991),
  counts_json TEXT NOT NULL CHECK(json_valid(counts_json) AND json_type(counts_json)='object' AND length(counts_json) BETWEEN 2 AND 1024),
  reclaimed_bytes INTEGER NOT NULL CHECK(reclaimed_bytes BETWEEN 0 AND 9007199254740991),
  bytes_basis TEXT NOT NULL CHECK(bytes_basis IN ('measured','estimate'))
);
CREATE INDEX idx_cleanup_summaries_time ON cleanup_summaries(recorded_at_ms DESC, id DESC);
