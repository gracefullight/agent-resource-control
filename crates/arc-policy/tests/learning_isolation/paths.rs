//! The learning path (contract.md, Phase 4): files and directories. The
//! learning-and-foreground cycle (`.arc-verify/phase-4-learning-foreground/
//! contract.md`) lists every declared module explicitly; no lane creates a
//! learning module outside these paths. Its integration adds the two traffic
//! files that consume learned estimates: the expected-time backfill
//! (`scheduling/expected.rs`, TRF-022) and the recorded grant that carries
//! the foreground headroom and backfill evidence (`admission/grant.rs`).
pub const LEARNING_PATHS: &str =
    "crates/arc-policy/src/learning.rs crates/arc-policy/src/learning \
    crates/arc-storage/src/learning.rs crates/arc-storage/src/learning \
    crates/arc-storage/src/learning_stats.rs crates/arc-storage/src/learning_stats \
    crates/arc-storage/src/adaptive_windows.rs crates/arc-storage/src/adaptive_windows \
    crates/arc-storage/src/policy/learned.rs crates/arc-daemon/src/learning_dispatch.rs \
    crates/arc-daemon/src/db_worker/learning_tuning.rs \
    crates/arc-policy/src/learning/foreground.rs crates/arc-policy/src/learning/backfill.rs \
    crates/arc-policy/src/learning/explore.rs crates/arc-policy/src/learning/host_profile.rs \
    crates/arc-policy/src/learning/rebuild_cost.rs \
    crates/arc-storage/src/learning/foreground.rs \
    crates/arc-storage/src/learning/backfill.rs \
    crates/arc-storage/src/learning/exploration.rs \
    crates/arc-storage/src/learning/versions.rs \
    crates/arc-storage/src/learning/rebuild_cost.rs \
    crates/arc-storage/src/learning/host_profile.rs \
    crates/arc-storage/src/learning/effect.rs crates/arc-storage/src/learning/estimate.rs \
    crates/arc-storage/src/meter_core_hours.rs crates/arc-platform/src/host_profile.rs \
    crates/arc-daemon/src/sweep/cache/rank.rs \
    crates/arc-storage/src/jobs/traffic/scheduling/expected.rs \
    crates/arc-storage/src/jobs/traffic/admission/grant.rs";
