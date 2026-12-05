//! Lane A (task-2a; TRF-022): pure rules of expected-time backfill.
//!
//! A queued short job may start ahead of a waiting job only when its
//! expected completion fits before that job's earliest start, computed from
//! the running jobs' expected completions. The expected duration is the
//! learned P95 when confidence reaches
//! `PolicyTuning::backfill_confidence_threshold`, else the static class
//! estimate (`static_*_duration_ms`); only a confident learned expectation
//! may pass ([`may_pass`]). The decision records both times
//! (`LearnedEvidence::{expected_completion_at_ms, waiting_start_at_ms,
//! estimate_basis}`) with reason `expected_time_backfill`. The existing
//! size-based backfill (TRF-013 item 5) is unchanged; this rule applies
//! where that backfill no longer may pass the waiter (its aged turn).
use super::{EstimateBasis, PolicyTuning};
use arc_traffic::{Active, Resources, TrafficClass};

/// The static class estimate.
pub fn static_duration_ms(tuning: &PolicyTuning, class: TrafficClass) -> u64 {
    match class {
        TrafficClass::Build => tuning.static_build_duration_ms,
        TrafficClass::Test => tuning.static_test_duration_ms,
        TrafficClass::Lint => tuning.static_lint_duration_ms,
        TrafficClass::Typecheck => tuning.static_typecheck_duration_ms,
    }
}

/// The nearest-rank P95 of recorded durations; `None` without one.
pub fn p95_ms(durations: &mut [u64]) -> Option<u64> {
    if durations.is_empty() {
        return None;
    }
    durations.sort_unstable();
    let rank = (durations.len() * 95).div_ceil(100).max(1);
    durations.get(rank - 1).copied()
}

/// One expected duration and where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expected {
    pub duration_ms: u64,
    pub basis: EstimateBasis,
}

/// The learned P95 when `confidence` reaches the threshold, else static.
pub fn expected(
    tuning: &PolicyTuning,
    class: TrafficClass,
    learned_p95_ms: Option<u64>,
    confidence: f64,
) -> Expected {
    match learned_p95_ms {
        Some(duration_ms)
            if confidence.is_finite() && confidence >= tuning.backfill_confidence_threshold =>
        {
            Expected {
                duration_ms,
                basis: EstimateBasis::Learned,
            }
        }
        _ => Expected {
            duration_ms: static_duration_ms(tuning, class),
            basis: EstimateBasis::Static,
        },
    }
}

/// A running job's expected completion: its start plus its expected
/// duration, and never before now (an overrunning job may end any time).
pub fn completion_at_ms(started_at_ms: u64, duration_ms: u64, now_ms: u64) -> u64 {
    started_at_ms.saturating_add(duration_ms).max(now_ms)
}

/// One running short job: its class, held reservation and expected end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Running {
    pub class: TrafficClass,
    pub reservation: Resources,
    pub completion_at_ms: u64,
}

fn release(active: &mut Active, running: &Running) {
    let count = match running.class {
        TrafficClass::Build => &mut active.build,
        TrafficClass::Test => &mut active.test,
        TrafficClass::Lint => &mut active.lint,
        TrafficClass::Typecheck => &mut active.typecheck,
    };
    *count = count.saturating_sub(1);
    active.resources.cpu_millis = active
        .resources
        .cpu_millis
        .saturating_sub(running.reservation.cpu_millis);
    active.resources.memory_bytes = active
        .resources
        .memory_bytes
        .saturating_sub(running.reservation.memory_bytes);
}

/// The earliest time the waiting job can start: now when it fits, else the
/// expected completion after which, releasing the running jobs in order of
/// expected completion, it fits. `None` when it never fits.
pub fn earliest_start_ms(
    mut active: Active,
    running: &[Running],
    fits: impl Fn(Active) -> bool,
    now_ms: u64,
) -> Option<u64> {
    if fits(active) {
        return Some(now_ms);
    }
    let mut ordered = running.to_vec();
    ordered.sort_by_key(|job| job.completion_at_ms);
    ordered.into_iter().find_map(|job| {
        release(&mut active, &job);
        fits(active).then_some(job.completion_at_ms)
    })
}

/// The rule itself: the short job's expected completion is not after the
/// waiting job's earliest start.
pub fn fits_before(expected_completion_at_ms: u64, waiting_start_at_ms: u64) -> bool {
    expected_completion_at_ms <= waiting_start_at_ms
}

/// Whether a short job may pass the aged waiter: its expected completion
/// fits, and that expectation is a confident learned P95. A static class
/// estimate never passes the aged L0 turn: at that turn the L0 decision
/// (TRF-013 item 5, unchanged) is to hold the short job, so admitting on a
/// static estimate would change L0 itself (with the default estimates the
/// third short job of `trf_013_item_5_backfill` would start instead of
/// waiting), and admitting on a low-confidence one would let low confidence
/// raise concurrency (SRS 11.6). It is still recorded with both times.
pub fn may_pass(
    basis: EstimateBasis,
    expected_completion_at_ms: u64,
    waiting_start_at_ms: u64,
) -> bool {
    basis == EstimateBasis::Learned && fits_before(expected_completion_at_ms, waiting_start_at_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_learned_p95_is_used_only_when_confident_and_otherwise_the_static_estimate() {
        let tuning = PolicyTuning {
            backfill_confidence_threshold: 0.6,
            ..PolicyTuning::default()
        };
        let mut durations = [400, 100, 300, 200];
        assert_eq!(p95_ms(&mut durations), Some(400));
        assert_eq!(p95_ms(&mut []), None);
        let learned = expected(&tuning, TrafficClass::Lint, Some(400), 0.66);
        assert_eq!(
            learned,
            Expected {
                duration_ms: 400,
                basis: EstimateBasis::Learned
            }
        );
        let low = expected(&tuning, TrafficClass::Lint, Some(400), 0.5);
        assert_eq!(low.basis, EstimateBasis::Static);
        assert_eq!(low.duration_ms, tuning.static_lint_duration_ms);
        assert_eq!(
            expected(&tuning, TrafficClass::Build, None, 1.0).duration_ms,
            tuning.static_build_duration_ms
        );
    }

    #[test]
    fn the_earliest_start_follows_the_running_jobs_expected_completions() {
        let unit = Resources {
            cpu_millis: 1_000,
            memory_bytes: 1,
        };
        let active = Active {
            test: 1,
            lint: 1,
            resources: Resources {
                cpu_millis: 2_000,
                memory_bytes: 2,
            },
            ..Active::default()
        };
        let running = [
            Running {
                class: TrafficClass::Test,
                reservation: unit,
                completion_at_ms: 900,
            },
            Running {
                class: TrafficClass::Lint,
                reservation: unit,
                completion_at_ms: 300,
            },
        ];
        // A build needs the whole CPU budget: both must end first.
        let build = |a: Active| a.resources.cpu_millis == 0;
        assert_eq!(earliest_start_ms(active, &running, build, 10), Some(900));
        // One slot suffices once the first ends.
        let one = |a: Active| a.resources.cpu_millis <= 1_000;
        assert_eq!(earliest_start_ms(active, &running, one, 10), Some(300));
        assert_eq!(earliest_start_ms(active, &running, |_| true, 10), Some(10));
        assert_eq!(earliest_start_ms(active, &running, |_| false, 10), None);
        assert!(fits_before(900, 900) && !fits_before(901, 900));
        assert!(may_pass(EstimateBasis::Learned, 900, 900));
        assert!(!may_pass(EstimateBasis::Learned, 901, 900));
        assert!(!may_pass(EstimateBasis::Static, 100, 900));
        assert_eq!(completion_at_ms(100, 50, 400), 400);
        assert_eq!(completion_at_ms(100, 500, 400), 600);
    }
}
