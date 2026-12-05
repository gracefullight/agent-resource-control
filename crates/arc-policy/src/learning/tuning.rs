//! Internal learning thresholds (SRS 11.4-11.7, DEC-020, ADR-004). Compiled
//! defaults, never a UI or CLI input.
//!
//! **The explicit daemon configuration file.** The daemon reads
//! `ARC_POLICY_TUNING_FILE` once at startup: an absolute path to one JSON
//! object whose keys are a subset of the fields below (a missing key keeps
//! its default). An unreadable, invalid, unknown-key or out-of-range file
//! stops startup with an actionable message. Unset in production: nothing is
//! read and [`PolicyTuning::default`] applies.
use serde::Deserialize;

pub const TUNING_FILE_ENV: &str = "ARC_POLICY_TUNING_FILE";
/// Larger tuning files are refused.
pub const MAX_TUNING_BYTES: usize = 4096;
/// A static class duration estimate is at most one day.
const MAX_DURATION_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PolicyTuning {
    /// EWMA weight of the newest observation, in (0, 1] (SRS 11.4).
    pub ewma_alpha: f64,
    /// Buckets of the bounded peak-RSS histogram behind the P95 estimate.
    pub histogram_buckets: u32,
    /// Upper edge of the histogram's last bucket, in bytes.
    pub histogram_max_bytes: u64,
    /// Samples below which an uncertainty penalty applies and a learned
    /// estimate never replaces the static one.
    pub min_samples: u32,
    /// Confidence in [0, 1] needed before a learned estimate is applied or a
    /// window grows (SRS 11.6: low confidence never raises concurrency).
    pub confidence_threshold: f64,
    /// Multiplier (>= 1) on the P95 while samples are below `min_samples`.
    pub uncertainty_penalty: f64,
    /// Consecutive same-direction outcomes before a window step (hysteresis).
    pub hysteresis_count: u32,
    /// At most one window step per signature in this interval (R-013).
    pub adaptive_interval_ms: u64,
    /// Recent completed jobs per signature compared by the regression guard.
    pub regression_window_jobs: u32,
    /// Failure-rate increase in [0, 1] that rejects a candidate window (POL-007).
    pub regression_failure_rate_delta: f64,
    /// Swap growth, in bytes, that rejects a candidate window (POL-007).
    pub regression_swap_growth_bytes: u64,
    // Phase 4 learning-and-foreground keys (contract
    // `.arc-verify/phase-4-learning-foreground/contract.md`; owner lane in
    // brackets). Lanes only read them.
    /// [A, POL-008] One headroom step, permille of the static budgets.
    pub foreground_step_permille: u32,
    /// [A, POL-008] The L0 bound of the foreground headroom, permille.
    pub foreground_bound_permille: u32,
    /// [A, POL-008] At most one headroom step in this interval.
    pub foreground_interval_ms: u64,
    /// [A, POL-008] Foreground observations before a headroom step.
    pub foreground_min_samples: u32,
    /// [A, TRF-022] Static expected duration of a Build job, ms.
    pub static_build_duration_ms: u64,
    /// [A, TRF-022] Static expected duration of a Test job, ms.
    pub static_test_duration_ms: u64,
    /// [A, TRF-022] Static expected duration of a Lint job, ms.
    pub static_lint_duration_ms: u64,
    /// [A, TRF-022] Static expected duration of a Typecheck job, ms.
    pub static_typecheck_duration_ms: u64,
    /// [A, TRF-022] Confidence in [0, 1] before a learned P95 duration
    /// replaces the static class estimate.
    pub backfill_confidence_threshold: f64,
    /// [B, POL-012] Explorations allowed per signature before the budget is
    /// spent; 0 disables exploration.
    pub exploration_budget: u32,
    /// [B, POL-011] Seed of the deterministic exploration generator.
    pub exploration_seed: u64,
    /// [B, POL-011] Confidence in [0, 1] above which exploring is allowed.
    pub exploration_confidence_threshold: f64,
    /// [B, POL-014] Present a host profile instead of the OS reading (tests
    /// only, through this file); both or neither.
    pub host_logical_cores: Option<u32>,
    pub host_memory_bytes: Option<u64>,
    /// [B, POL-009] Measured producing jobs before a learned rebuild cost
    /// orders cleanup.
    pub rebuild_cost_min_samples: u32,
    // Phase 4 traffic-polish keys (contract
    // `.arc-verify/phase-4-traffic-polish/contract.md`; owner lane in
    // brackets). Lanes only read them.
    /// [B, TRF-012] Host disk I/O rate (read + written bytes per second)
    /// at or above which pressure is High and new Build and Test admissions wait.
    pub disk_io_high_bytes_per_sec: u64,
    /// [B, TRF-012] Rate at or below which High pressure returns to Normal
    /// (hysteresis); at most `disk_io_high_bytes_per_sec`.
    pub disk_io_normal_bytes_per_sec: u64,
    /// [A, TRF-020] Bytes of stdout plus stderr a coalesced twin's per-job
    /// spool keeps; beyond it the spool overflows and joiners run their own.
    pub coalesce_spool_max_bytes: u64,
}

impl Default for PolicyTuning {
    fn default() -> Self {
        Self {
            ewma_alpha: 0.3,
            histogram_buckets: 32,
            histogram_max_bytes: 64 * 1024 * 1024 * 1024,
            min_samples: 5,
            confidence_threshold: 0.8,
            uncertainty_penalty: 1.5,
            hysteresis_count: 3,
            adaptive_interval_ms: 10 * 60 * 1000,
            regression_window_jobs: 10,
            regression_failure_rate_delta: 0.2,
            regression_swap_growth_bytes: 512 * 1024 * 1024,
            foreground_step_permille: 50,
            foreground_bound_permille: 250,
            foreground_interval_ms: 10 * 60 * 1000,
            foreground_min_samples: 5,
            static_build_duration_ms: 5 * 60 * 1000,
            static_test_duration_ms: 2 * 60 * 1000,
            static_lint_duration_ms: 30 * 1000,
            static_typecheck_duration_ms: 60 * 1000,
            backfill_confidence_threshold: 0.8,
            exploration_budget: 4,
            exploration_seed: 0x9E37_79B9_7F4A_7C15,
            exploration_confidence_threshold: 0.9,
            host_logical_cores: None,
            host_memory_bytes: None,
            rebuild_cost_min_samples: 3,
            disk_io_high_bytes_per_sec: 512 * 1024 * 1024,
            disk_io_normal_bytes_per_sec: 256 * 1024 * 1024,
            coalesce_spool_max_bytes: 64 * 1024 * 1024,
        }
    }
}

impl PolicyTuning {
    pub const INVALID: &'static str = "invalid ARC_POLICY_TUNING_FILE: expected an absolute path to a JSON object with known learning keys in range (see .arc-verify/phase-4-learning-foreground/contract.md)";

    pub fn is_valid(&self) -> bool {
        let unit = |v: f64| v.is_finite() && (0.0..=1.0).contains(&v);
        self.ewma_alpha.is_finite()
            && self.ewma_alpha > 0.0
            && self.ewma_alpha <= 1.0
            && (2..=256).contains(&self.histogram_buckets)
            && self.histogram_max_bytes > 0
            && self.min_samples >= 1
            && unit(self.confidence_threshold)
            && self.uncertainty_penalty.is_finite()
            && self.uncertainty_penalty >= 1.0
            && self.hysteresis_count >= 1
            && self.regression_window_jobs >= 1
            && unit(self.regression_failure_rate_delta)
            && (1..=1000).contains(&self.foreground_step_permille)
            && self.foreground_bound_permille <= 1000
            && self.foreground_interval_ms >= 1
            && self.foreground_min_samples >= 1
            && [
                self.static_build_duration_ms,
                self.static_test_duration_ms,
                self.static_lint_duration_ms,
                self.static_typecheck_duration_ms,
            ]
            .iter()
            .all(|ms| (1..=MAX_DURATION_MS).contains(ms))
            && unit(self.backfill_confidence_threshold)
            && unit(self.exploration_confidence_threshold)
            && self.host_logical_cores.is_some() == self.host_memory_bytes.is_some()
            && self.host_logical_cores.is_none_or(|n| n >= 1)
            && self.host_memory_bytes.is_none_or(|n| n >= 1)
            && self.rebuild_cost_min_samples >= 1
            && self.disk_io_normal_bytes_per_sec >= 1
            && self.disk_io_normal_bytes_per_sec <= self.disk_io_high_bytes_per_sec
            && self.coalesce_spool_max_bytes >= 1
    }

    /// The host profile this file presents, if any (POL-014).
    pub fn host_profile_override(&self) -> Option<super::HostProfile> {
        Some(super::HostProfile {
            logical_cores: self.host_logical_cores?,
            memory_bytes: self.host_memory_bytes?,
        })
    }

    /// Parse and validate one tuning file's bytes.
    pub fn from_json(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > MAX_TUNING_BYTES {
            return Err(Self::INVALID);
        }
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Self::INVALID)?;
        if !value.is_object() {
            return Err(Self::INVALID);
        }
        let tuning: Self = serde_json::from_value(value).map_err(|_| Self::INVALID)?;
        tuning.is_valid().then_some(tuning).ok_or(Self::INVALID)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_file_keeps_defaults_and_unknown_or_out_of_range_keys_are_refused() {
        assert!(PolicyTuning::default().is_valid());
        let partial = PolicyTuning::from_json(br#"{"min_samples": 2}"#).unwrap();
        assert_eq!(partial.min_samples, 2);
        assert_eq!(partial.ewma_alpha, PolicyTuning::default().ewma_alpha);
        for invalid in [
            &br#"{"window": 4}"#[..],
            br#"{"ewma_alpha": 0}"#,
            br#"{"confidence_threshold": 1.5}"#,
            br#"{"hysteresis_count": 0}"#,
            br#"[]"#,
            b"not json",
        ] {
            assert_eq!(PolicyTuning::from_json(invalid), Err(PolicyTuning::INVALID));
        }
        assert!(PolicyTuning::from_json(&[b' '; MAX_TUNING_BYTES + 1]).is_err());
    }

    /// Every key at once, at its widest value, fits the file limit.
    #[test]
    fn a_file_with_every_key_fits_the_limit_and_new_keys_are_range_checked() {
        let full = br#"{"ewma_alpha": 0.333333333333, "histogram_buckets": 256,
            "histogram_max_bytes": 18446744073709551615, "min_samples": 4294967295,
            "confidence_threshold": 0.999999999999, "uncertainty_penalty": 1.555555555555,
            "hysteresis_count": 4294967295, "adaptive_interval_ms": 18446744073709551615,
            "regression_window_jobs": 4294967295, "regression_failure_rate_delta": 0.222222222222,
            "regression_swap_growth_bytes": 18446744073709551615,
            "foreground_step_permille": 1000, "foreground_bound_permille": 1000,
            "foreground_interval_ms": 18446744073709551615, "foreground_min_samples": 4294967295,
            "static_build_duration_ms": 86400000, "static_test_duration_ms": 86400000,
            "static_lint_duration_ms": 86400000, "static_typecheck_duration_ms": 86400000,
            "backfill_confidence_threshold": 0.888888888888, "exploration_budget": 4294967295,
            "exploration_seed": 18446744073709551615,
            "exploration_confidence_threshold": 0.999999999999,
            "host_logical_cores": 4294967295, "host_memory_bytes": 18446744073709551615,
            "rebuild_cost_min_samples": 4294967295,
            "disk_io_high_bytes_per_sec": 18446744073709551615,
            "disk_io_normal_bytes_per_sec": 18446744073709551615,
            "coalesce_spool_max_bytes": 18446744073709551615}"#;
        assert!(full.len() <= MAX_TUNING_BYTES, "{}", full.len());
        let tuning = PolicyTuning::from_json(full).unwrap();
        assert_eq!(tuning.exploration_seed, u64::MAX);
        assert_eq!(
            tuning.host_profile_override(),
            Some(crate::learning::HostProfile {
                logical_cores: u32::MAX,
                memory_bytes: u64::MAX,
            })
        );
        assert_eq!(PolicyTuning::default().host_profile_override(), None);
        for invalid in [
            &br#"{"foreground_step_permille": 0}"#[..],
            br#"{"foreground_bound_permille": 1001}"#,
            br#"{"foreground_interval_ms": 0}"#,
            br#"{"static_test_duration_ms": 0}"#,
            br#"{"static_build_duration_ms": 86400001}"#,
            br#"{"backfill_confidence_threshold": -0.1}"#,
            br#"{"exploration_confidence_threshold": 2}"#,
            br#"{"host_logical_cores": 8}"#,
            br#"{"host_logical_cores": 0, "host_memory_bytes": 1}"#,
            br#"{"rebuild_cost_min_samples": 0}"#,
            br#"{"disk_io_normal_bytes_per_sec": 0}"#,
            br#"{"disk_io_high_bytes_per_sec": 1, "disk_io_normal_bytes_per_sec": 2}"#,
            br#"{"coalesce_spool_max_bytes": 0}"#,
        ] {
            assert_eq!(PolicyTuning::from_json(invalid), Err(PolicyTuning::INVALID));
        }
    }
}
