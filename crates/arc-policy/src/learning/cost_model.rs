//! Lane A (task-2a): the pure L1 online cost model (SRS 11.4; POL-002,
//! POL-006): per-signature EWMA of CPU core-seconds, peak RSS and duration,
//! a bounded peak-RSS histogram with its P95, and the uncertainty penalty
//! below `PolicyTuning::min_samples`.
//!
//! Plain Rust arithmetic over counts the daemon keeps in SQLite (SRS 11.2):
//! no model runtime, no network. The histogram has geometric buckets (each
//! edge is `sqrt(2)` times the previous one, the last is
//! `histogram_max_bytes`), so the P95 is the upper edge of the bucket that
//! holds the 95th-percentile sample: never below an observed sample of that
//! rank, and at most about 41 % above it. Counts are halved once their sum
//! exceeds [`HISTOGRAM_CAP`], so the histogram stays bounded and recent jobs
//! keep their weight.
use super::PolicyTuning;
use arc_traffic::Resources;

/// Sum of histogram counts above which every count is halved.
pub const HISTOGRAM_CAP: u64 = 1024;
/// The tail quantile used for memory reservations (SRS 11.4).
pub const TAIL_QUANTILE: f64 = 0.95;

/// One completed job's measured costs, from its job Meter readings. An
/// unobserved value is `None` and leaves its EWMA unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Observation {
    pub cpu_core_seconds: Option<f64>,
    pub peak_rss_bytes: Option<u64>,
    pub duration_ms: Option<u64>,
}

/// The learned statistics of one `WorkloadSignature`.
#[derive(Debug, Clone, PartialEq)]
pub struct CostStats {
    /// Folded jobs with a measured peak RSS.
    pub sample_count: u64,
    pub ewma_cpu_core_seconds: Option<f64>,
    pub ewma_peak_rss_bytes: Option<f64>,
    pub ewma_duration_ms: Option<f64>,
    /// Peak-RSS bucket counts, `histogram_buckets` long.
    pub histogram: Vec<u64>,
}

/// Upper edge of bucket `index`, in bytes.
pub fn bucket_edge(index: usize, tuning: &PolicyTuning) -> u64 {
    let buckets = tuning.histogram_buckets as usize;
    let steps = buckets.saturating_sub(1).saturating_sub(index) as f64;
    let edge = (tuning.histogram_max_bytes as f64) * 2f64.powf(-steps / 2.0);
    (edge.ceil() as u64).clamp(1, tuning.histogram_max_bytes)
}

/// The bucket of `bytes`: the first whose upper edge holds it; larger
/// values fall into the last bucket.
pub fn bucket_of(bytes: u64, tuning: &PolicyTuning) -> usize {
    let buckets = tuning.histogram_buckets as usize;
    (0..buckets)
        .find(|index| bytes <= bucket_edge(*index, tuning))
        .unwrap_or(buckets.saturating_sub(1))
}

fn ewma(previous: Option<f64>, observed: Option<f64>, alpha: f64) -> Option<f64> {
    match (previous, observed.filter(|v| v.is_finite() && *v >= 0.0)) {
        (Some(previous), Some(now)) => Some(alpha * now + (1.0 - alpha) * previous),
        (None, Some(now)) => Some(now),
        (previous, None) => previous,
    }
}

impl CostStats {
    /// No sample yet.
    pub fn empty(tuning: &PolicyTuning) -> Self {
        Self {
            sample_count: 0,
            ewma_cpu_core_seconds: None,
            ewma_peak_rss_bytes: None,
            ewma_duration_ms: None,
            histogram: vec![0; tuning.histogram_buckets as usize],
        }
    }

    /// Fold one completed job (SRS 11.4: `est = α·observed + (1-α)·est`).
    /// A histogram of another length (the tuning changed) restarts empty.
    pub fn fold(&mut self, observation: Observation, tuning: &PolicyTuning) {
        let alpha = tuning.ewma_alpha;
        self.ewma_cpu_core_seconds = ewma(
            self.ewma_cpu_core_seconds,
            observation.cpu_core_seconds,
            alpha,
        );
        self.ewma_duration_ms = ewma(
            self.ewma_duration_ms,
            observation.duration_ms.map(|v| v as f64),
            alpha,
        );
        let Some(peak) = observation.peak_rss_bytes else {
            return;
        };
        self.ewma_peak_rss_bytes = ewma(self.ewma_peak_rss_bytes, Some(peak as f64), alpha);
        if self.histogram.len() != tuning.histogram_buckets as usize {
            self.histogram = vec![0; tuning.histogram_buckets as usize];
        }
        let bucket = bucket_of(peak, tuning);
        self.histogram[bucket] = self.histogram[bucket].saturating_add(1);
        if self.histogram.iter().sum::<u64>() > HISTOGRAM_CAP {
            for count in &mut self.histogram {
                *count = count.div_ceil(2);
            }
        }
        self.sample_count = self.sample_count.saturating_add(1);
    }

    /// The P95 of peak RSS: the upper edge of the bucket holding the
    /// 95th-percentile sample. `None` without a sample in this histogram.
    pub fn p95_bytes(&self, tuning: &PolicyTuning) -> Option<u64> {
        if self.histogram.len() != tuning.histogram_buckets as usize {
            return None;
        }
        let total: u64 = self.histogram.iter().sum();
        if total == 0 {
            return None;
        }
        let rank = ((total as f64) * TAIL_QUANTILE).ceil().max(1.0) as u64;
        let mut seen = 0u64;
        self.histogram
            .iter()
            .enumerate()
            .find_map(|(index, count)| {
                seen += count;
                (seen >= rank).then(|| bucket_edge(index, tuning))
            })
    }

    /// Confidence in [0, 1): `n / (n + 1)` of the folded samples, 0 when the
    /// histogram holds none (SRS 11.6: low confidence never raises
    /// concurrency).
    pub fn confidence(&self, tuning: &PolicyTuning) -> f64 {
        if self.p95_bytes(tuning).is_none() {
            return 0.0;
        }
        let n = self.sample_count as f64;
        n / (n + 1.0)
    }

    /// Thousandths of [`Self::confidence`], rounded down.
    pub fn confidence_permille(&self, tuning: &PolicyTuning) -> u32 {
        ((self.confidence(tuning) * 1000.0).floor() as u32).min(1000)
    }

    /// At least `min_samples` and the confidence threshold: only then may a
    /// learned estimate replace the static one.
    pub fn is_confident(&self, tuning: &PolicyTuning) -> bool {
        self.sample_count >= u64::from(tuning.min_samples)
            && self.confidence(tuning) >= tuning.confidence_threshold
    }

    /// The memory estimate: the P95, multiplied by the uncertainty penalty
    /// while samples are below `min_samples` (SRS 11.4). Never the mean.
    pub fn memory_estimate_bytes(&self, tuning: &PolicyTuning) -> Option<u64> {
        let p95 = self.p95_bytes(tuning)?;
        if self.sample_count >= u64::from(tuning.min_samples) {
            return Some(p95);
        }
        let penalized = (p95 as f64 * tuning.uncertainty_penalty).ceil();
        Some(if penalized >= u64::MAX as f64 {
            u64::MAX
        } else {
            penalized as u64
        })
    }

    /// The average cores a job of this signature used: EWMA CPU core-seconds
    /// over EWMA duration, in millicores (rounded up, at least 1).
    pub fn cpu_millis(&self) -> Option<u64> {
        let cpu = self.ewma_cpu_core_seconds?;
        let seconds = self.ewma_duration_ms? / 1000.0;
        if seconds.is_nan() || seconds <= 0.0 || !cpu.is_finite() {
            return None;
        }
        let millis = (cpu / seconds * 1000.0).ceil();
        Some(if millis >= u64::MAX as f64 {
            u64::MAX
        } else {
            (millis as u64).max(1)
        })
    }

    /// The learned reservation when the estimate is confident: memory from
    /// the P95 and CPU from the EWMA (the static CPU when unknown), each kept
    /// within `[1, budget]`. `None` keeps the static reservation.
    pub fn reservation(
        &self,
        fixed: Resources,
        budget: Resources,
        tuning: &PolicyTuning,
    ) -> Option<Resources> {
        if !self.is_confident(tuning) {
            return None;
        }
        let memory = self.memory_estimate_bytes(tuning)?;
        let cpu = self.cpu_millis().unwrap_or(fixed.cpu_millis);
        Some(Resources {
            cpu_millis: cpu.clamp(1, budget.cpu_millis.max(1)),
            memory_bytes: memory.clamp(1, budget.memory_bytes.max(1)),
        })
    }
}

#[cfg(test)]
mod tests;
