-- Phase 5 (expand-only; SRS NFR-028 L2452, §11.6 Safety Envelope): the
-- power reason a learned decision was held for. Both columns are nullable
-- and default NULL, so no existing row, index or constraint changes and
-- nothing is backfilled; NULL means no power reason applied (or the row
-- predates this migration). Values are arc_ipc::power::PowerReason. An
-- exploration paused for power reuses the free-text
-- policy_explorations.refused_reason (migration 0019); no CHECK-constrained
-- table is rebuilt.
ALTER TABLE policy_adaptive_windows ADD COLUMN power_reason TEXT
  CHECK(power_reason IS NULL OR power_reason IN ('on_battery','low_power_mode','thermal_serious'));
ALTER TABLE policy_decisions ADD COLUMN power_reason TEXT
  CHECK(power_reason IS NULL OR power_reason IN ('on_battery','low_power_mode','thermal_serious'));
