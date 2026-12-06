//! Lane B (task-2b): the pure Adaptive Execution Window rules (SRS 11.6,
//! 11.7; POL-005, POL-007, TRF-011, R-013). Storage
//! (`arc_storage::adaptive_windows`) feeds the recorded runs of one
//! signature in; this module decides, with no clock or I/O of its own.
//!
//! - **Outcome of one completed run** ([`classify`]): `Stressed` when it
//!   overlapped another run of its signature and that coincided with
//!   Warning (the SRS "High") or Critical pressure, swap growth or lower
//!   throughput than running serially; `Clean` when it succeeded with no
//!   such sign; otherwise `Neutral`.
//! - **Hysteresis** ([`assess`]): a step needs `hysteresis_count`
//!   consecutive same-direction outcomes since the last change; a `Neutral`
//!   or opposite outcome breaks the streak, so alternating samples never step.
//! - **Rate limit**: at most one step per signature per
//!   `adaptive_interval_ms` (R-013, SRS 11.6 "no 1→10 oscillation").
//! - **Bounds**: a step is exactly one, inside `[1, l0_bound]`.
//! - **Confidence**: growth needs `confidence >= confidence_threshold`; a
//!   shrink never does (low confidence never raises concurrency).
//! - **Regression guard** (POL-007, SRS 11.7 step 6): after a learned window
//!   grows or shrinks, its recent failure rate and swap growth are compared
//!   with the previous version's. A regression returns to the static L0
//!   window immediately with its `fallback_reason`.
//!
//! - **Power** (NFR-028, Phase 5): on battery, in Low Power Mode or under
//!   serious thermal pressure (`super::power`) a window is not grown; a
//!   shrink and the regression guard still apply.
//!
//! Nothing here signals or stops a job: a smaller window only makes new
//! admissions wait.
use super::{power::PowerHolds, FallbackReason, LearningReason, PolicyTuning};
use arc_core::meter::MemoryPressure;

/// The recorded facts of one completed run of a signature.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    /// Largest number of RUNNING jobs of the signature (itself included)
    /// seen at one of its samples.
    pub overlap: u32,
    /// Highest host memory pressure seen at its samples.
    pub max_pressure: Option<MemoryPressure>,
    /// Host swap growth across its samples (last maximum minus first), bytes.
    pub swap_growth_bytes: Option<i64>,
    /// Exited with code 0.
    pub succeeded: bool,
    /// Child start to completion, ms.
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Clean,
    Stressed,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Grow,
    Shrink,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grow => "grow",
            Self::Shrink => "shrink",
        }
    }
}

/// Warning (the SRS "High") or Critical.
pub fn elevated(pressure: Option<MemoryPressure>) -> bool {
    matches!(
        pressure,
        Some(MemoryPressure::Warning | MemoryPressure::Critical)
    )
}

/// Severity order of a recorded pressure (`None` lowest).
pub fn severity(pressure: Option<MemoryPressure>) -> u8 {
    match pressure {
        Some(MemoryPressure::Critical) => 3,
        Some(MemoryPressure::Warning) => 2,
        Some(MemoryPressure::Normal) => 1,
        None => 0,
    }
}

/// One run's outcome. `solo_baseline_ms` is the mean duration of the
/// signature's recent clean runs that did not overlap: a run sharing the
/// host with `k` runs of its signature lost throughput when it took longer
/// than running them one after another (`k × baseline`).
pub fn classify(run: &Run, solo_baseline_ms: Option<u64>) -> Outcome {
    if run.overlap >= 2 {
        let swap = run.swap_growth_bytes.is_some_and(|bytes| bytes > 0);
        let slower = match (run.duration_ms, solo_baseline_ms) {
            (Some(duration), Some(baseline)) if baseline > 0 => {
                duration > baseline.saturating_mul(u64::from(run.overlap))
            }
            _ => false,
        };
        if elevated(run.max_pressure) || swap || slower {
            return Outcome::Stressed;
        }
    }
    if run.succeeded && !elevated(run.max_pressure) {
        Outcome::Clean
    } else {
        Outcome::Neutral
    }
}

/// Confidence in [0, 1] of a signature with `sample_count` completed
/// observed runs: it reaches 1 at `min_samples`.
pub fn confidence(sample_count: u64, tuning: &PolicyTuning) -> f64 {
    let min = f64::from(tuning.min_samples.max(1));
    (sample_count as f64 / min).min(1.0)
}

/// Thousandths of [`confidence`], for `LearnedEvidence`.
pub fn permille(confidence: f64) -> u32 {
    (confidence.clamp(0.0, 1.0) * 1000.0).round() as u32
}

/// The stored state of one signature's window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub size: u32,
    pub l0_bound: u32,
    /// The static (L0) class window.
    pub static_window: u32,
    pub last_change_at_ms: Option<u64>,
    pub last_reason: Option<LearningReason>,
    pub fallback: Option<FallbackReason>,
    /// The failure rate and swap growth of the runs before the last change.
    pub previous_failure_rate: Option<f64>,
    pub previous_swap_growth_bytes: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Keep,
    /// One step to the given size.
    Shrink(u32),
    Grow(u32),
    /// Back to the static window.
    Fallback(FallbackReason),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Assessment {
    pub step: Step,
    /// The current same-direction streak since the last change.
    pub pending: Option<(Direction, u32)>,
    pub recent_failure_rate: Option<f64>,
    pub recent_swap_growth_bytes: Option<i64>,
    pub confidence: f64,
}

/// The failure rate and largest swap growth of `runs`.
pub fn regression_stats(runs: &[Run]) -> (Option<f64>, Option<i64>) {
    if runs.is_empty() {
        return (None, None);
    }
    let failed = runs.iter().filter(|run| !run.succeeded).count();
    let swap = runs.iter().filter_map(|run| run.swap_growth_bytes).max();
    (Some(failed as f64 / runs.len() as f64), swap)
}

/// Decide one signature's window after a completed run.
///
/// `recent` holds the completed runs that started after the last change,
/// newest first (at most `max(hysteresis_count, regression_window_jobs)`);
/// `sample_count` counts every completed observed run of the signature.
pub fn assess(
    window: &Window,
    recent: &[Run],
    solo_baseline_ms: Option<u64>,
    sample_count: u64,
    tuning: &PolicyTuning,
    now_ms: u64,
) -> Assessment {
    let holds = super::power::current();
    assess_under(
        window,
        recent,
        solo_baseline_ms,
        sample_count,
        tuning,
        now_ms,
        holds,
    )
}

/// [`assess`] under the given power holds: with any hold a `Grow` step is
/// `Keep` (the streak stays pending).
pub fn assess_under(
    window: &Window,
    recent: &[Run],
    solo_baseline_ms: Option<u64>,
    sample_count: u64,
    tuning: &PolicyTuning,
    now_ms: u64,
    holds: PowerHolds,
) -> Assessment {
    let confidence = confidence(sample_count, tuning);
    let guarded = &recent[..recent.len().min(tuning.regression_window_jobs as usize)];
    let (failure_rate, swap_growth) = regression_stats(guarded);
    let mut assessment = Assessment {
        step: Step::Keep,
        pending: None,
        recent_failure_rate: failure_rate,
        recent_swap_growth_bytes: swap_growth,
        confidence,
    };
    let needed = tuning
        .hysteresis_count
        .min(tuning.regression_window_jobs)
        .max(1) as usize;
    if matches!(
        window.last_reason,
        Some(LearningReason::WindowGrown | LearningReason::WindowShrunk)
    ) && window.fallback.is_none()
        && guarded.len() >= needed
    {
        let previous_failures = window.previous_failure_rate.unwrap_or(0.0);
        let previous_swap = window.previous_swap_growth_bytes.unwrap_or(0).max(0);
        let threshold = i64::try_from(tuning.regression_swap_growth_bytes).unwrap_or(i64::MAX);
        if failure_rate
            .is_some_and(|rate| rate - previous_failures >= tuning.regression_failure_rate_delta)
        {
            assessment.step = Step::Fallback(FallbackReason::FailureRateRegression);
            return assessment;
        }
        if swap_growth.is_some_and(|swap| swap.saturating_sub(previous_swap) >= threshold) {
            assessment.step = Step::Fallback(FallbackReason::SwapGrowthRegression);
            return assessment;
        }
    }
    let mut outcomes = recent.iter().map(|run| classify(run, solo_baseline_ms));
    let direction = match outcomes.next() {
        Some(Outcome::Clean) => Direction::Grow,
        Some(Outcome::Stressed) => Direction::Shrink,
        Some(Outcome::Neutral) | None => return assessment,
    };
    let same = match direction {
        Direction::Grow => Outcome::Clean,
        Direction::Shrink => Outcome::Stressed,
    };
    let streak = 1 + outcomes.take_while(|outcome| *outcome == same).count() as u32;
    assessment.pending = Some((direction, streak));
    let rested = window
        .last_change_at_ms
        .is_none_or(|at| now_ms.saturating_sub(at) >= tuning.adaptive_interval_ms);
    if streak < tuning.hysteresis_count || !rested {
        return assessment;
    }
    let size = window.size.clamp(1, window.l0_bound.max(1));
    assessment.step = match direction {
        Direction::Grow
            if holds.is_empty()
                && confidence >= tuning.confidence_threshold
                && size < window.l0_bound =>
        {
            Step::Grow(size + 1)
        }
        Direction::Shrink if size > 1 => Step::Shrink(size - 1),
        _ => Step::Keep,
    };
    assessment
}

/// POL-012 item 2: the window a rollback to an earlier learned version
/// restores. The target is clamped to `[1, l0_bound]` and moves at most one
/// step; it rises only with `confidence >= confidence_threshold` on the
/// profile it was learned on (low confidence never raises concurrency); a
/// window in its anomaly fallback keeps its static L0 window. Inside
/// `adaptive_interval_ms` of the window's last change it does not move at
/// all (R-013: at most one step per interval, no oscillation).
pub fn restore(
    window: &Window,
    target: u32,
    confidence: f64,
    same_profile: bool,
    tuning: &PolicyTuning,
    now_ms: u64,
) -> u32 {
    let l0 = window.l0_bound.max(1);
    let size = window.size.clamp(1, l0);
    let rested = window
        .last_change_at_ms
        .is_none_or(|at| now_ms.saturating_sub(at) >= tuning.adaptive_interval_ms);
    if window.fallback.is_some() || !rested {
        return size;
    }
    let target = target.clamp(1, l0);
    if target > size {
        if same_profile && confidence >= tuning.confidence_threshold {
            size + 1
        } else {
            size
        }
    } else if target < size {
        size - 1
    } else {
        size
    }
}

#[cfg(test)]
#[path = "adaptive/tests.rs"]
mod tests;
