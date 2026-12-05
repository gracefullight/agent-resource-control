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
        }
    }
}

impl PolicyTuning {
    pub const INVALID: &'static str = "invalid ARC_POLICY_TUNING_FILE: expected an absolute path to a JSON object with known learning keys in range (see .arc-verify/phase-4-self-tuning/contract.md)";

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
}
