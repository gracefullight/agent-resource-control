use super::*;

const MIB: i64 = 1024 * 1024;

fn tuning() -> PolicyTuning {
    PolicyTuning {
        min_samples: 4,
        confidence_threshold: 1.0,
        hysteresis_count: 2,
        adaptive_interval_ms: 1000,
        regression_window_jobs: 4,
        ..PolicyTuning::default()
    }
}

fn run(overlap: u32, pressure: MemoryPressure, swap: i64, succeeded: bool) -> Run {
    Run {
        overlap,
        max_pressure: Some(pressure),
        swap_growth_bytes: Some(swap),
        succeeded,
        duration_ms: Some(100),
    }
}

fn clean() -> Run {
    run(1, MemoryPressure::Normal, 0, true)
}

fn stressed() -> Run {
    run(2, MemoryPressure::Warning, 0, true)
}

fn window(size: u32) -> Window {
    Window {
        size,
        l0_bound: 2,
        static_window: 1,
        last_change_at_ms: None,
        last_reason: None,
        fallback: None,
        previous_failure_rate: None,
        previous_swap_growth_bytes: None,
    }
}

#[test]
fn outcomes_need_overlap_for_stress_and_success_for_clean() {
    let warning = MemoryPressure::Warning;
    assert_eq!(classify(&stressed(), None), Outcome::Stressed);
    assert_eq!(
        classify(&run(2, MemoryPressure::Critical, 0, false), None),
        Outcome::Stressed
    );
    assert_eq!(
        classify(&run(2, MemoryPressure::Normal, MIB, true), None),
        Outcome::Stressed
    );
    // Warning without an overlapping run of the signature is not its fault.
    assert_eq!(classify(&run(1, warning, 0, true), None), Outcome::Neutral);
    assert_eq!(classify(&clean(), None), Outcome::Clean);
    assert_eq!(
        classify(&run(1, MemoryPressure::Normal, 0, false), None),
        Outcome::Neutral
    );
    // Lower throughput: two overlapping runs each slower than two solo runs.
    let mut slow = run(2, MemoryPressure::Normal, 0, true);
    slow.duration_ms = Some(201);
    assert_eq!(classify(&slow, Some(100)), Outcome::Stressed);
    slow.duration_ms = Some(200);
    assert_eq!(classify(&slow, Some(100)), Outcome::Clean);
    assert_eq!(classify(&slow, None), Outcome::Clean);
}

#[test]
fn hysteresis_confidence_and_bounds_gate_each_single_step() {
    let t = tuning();
    // One outcome alone never moves the window (hysteresis).
    let a = assess(&window(1), &[clean()], None, 4, &t, 0);
    assert_eq!(
        (a.step, a.pending),
        (Step::Keep, Some((Direction::Grow, 1)))
    );
    // Low confidence never grows, even with the streak reached.
    let a = assess(&window(1), &[clean(), clean()], None, 3, &t, 0);
    assert_eq!(a.step, Step::Keep);
    assert_eq!(permille(a.confidence), 750);
    let a = assess(&window(1), &[clean(), clean()], None, 4, &t, 0);
    assert_eq!(a.step, Step::Grow(2));
    // Never above the L0 bound or below 1, and exactly one step.
    assert_eq!(
        assess(&window(2), &[clean(), clean()], None, 9, &t, 0).step,
        Step::Keep
    );
    assert_eq!(
        assess(&window(1), &[stressed(), stressed()], None, 0, &t, 0).step,
        Step::Keep
    );
    let mut wide = window(3);
    wide.l0_bound = 5;
    assert_eq!(
        assess(&wide, &[stressed(), stressed(), stressed()], None, 0, &t, 0).step,
        Step::Shrink(2)
    );
}

#[test]
fn alternating_outcomes_and_the_rate_limit_never_step_more_than_once_per_interval() {
    let t = tuning();
    let alternating = [stressed(), clean(), stressed(), clean()];
    let a = assess(&window(2), &alternating, None, 9, &t, 0);
    assert_eq!(
        (a.step, a.pending),
        (Step::Keep, Some((Direction::Shrink, 1)))
    );
    let mut changed = window(2);
    changed.last_change_at_ms = Some(10_000);
    let streak = [stressed(), stressed()];
    assert_eq!(
        assess(&changed, &streak, None, 9, &t, 10_999).step,
        Step::Keep
    );
    assert_eq!(
        assess(&changed, &streak, None, 9, &t, 11_000).step,
        Step::Shrink(1)
    );
    // A neutral (failed, unstressed) run breaks a streak.
    let broken = [clean(), run(1, MemoryPressure::Normal, 0, false), clean()];
    assert_eq!(
        assess(&window(1), &broken, None, 9, &t, 0).pending,
        Some((Direction::Grow, 1))
    );
}

#[test]
fn a_regressing_candidate_returns_to_l0_with_its_fallback_reason() {
    let t = tuning();
    let mut grown = window(2);
    grown.last_reason = Some(LearningReason::WindowGrown);
    grown.last_change_at_ms = Some(0);
    grown.previous_failure_rate = Some(0.0);
    grown.previous_swap_growth_bytes = Some(0);
    let failing = [
        run(2, MemoryPressure::Normal, 0, false),
        run(2, MemoryPressure::Normal, 0, false),
    ];
    // The guard waits for min(hysteresis, regression window) runs ...
    assert_eq!(
        assess(&grown, &failing[..1], None, 9, &t, 1).step,
        Step::Keep
    );
    // ... and is not rate limited.
    let a = assess(&grown, &failing, None, 9, &t, 1);
    assert_eq!(
        a.step,
        Step::Fallback(FallbackReason::FailureRateRegression)
    );
    assert_eq!(a.recent_failure_rate, Some(1.0));
    let swapping = [
        run(2, MemoryPressure::Normal, 600 * MIB, true),
        run(2, MemoryPressure::Normal, 10 * MIB, true),
    ];
    let a = assess(&grown, &swapping, None, 9, &t, 1);
    assert_eq!(a.step, Step::Fallback(FallbackReason::SwapGrowthRegression));
    assert_eq!(a.recent_swap_growth_bytes, Some(600 * MIB));
    // Below the thresholds the candidate stays; stress may still shrink it.
    let mild = [
        run(2, MemoryPressure::Warning, 64 * MIB, true),
        run(2, MemoryPressure::Warning, 0, true),
    ];
    assert_eq!(
        assess(&grown, &mild, None, 9, &t, 1_000).step,
        Step::Shrink(1)
    );
    // A shrink from 3 to 2 creates a new version at any static window size.
    for static_window in 1..=3 {
        let shrunk = Window {
            l0_bound: 3,
            static_window,
            last_reason: Some(LearningReason::WindowShrunk),
            ..grown
        };
        assert_eq!(
            assess(&shrunk, &failing, None, 9, &t, 1).step,
            Step::Fallback(FallbackReason::FailureRateRegression),
            "static window {static_window}"
        );
        assert_eq!(
            assess(&shrunk, &swapping, None, 9, &t, 1).step,
            Step::Fallback(FallbackReason::SwapGrowthRegression),
            "static window {static_window}"
        );
    }
    // The guard applies only to a learned change that has yet to fall back.
    let mut fallen = grown;
    fallen.fallback = Some(FallbackReason::FailureRateRegression);
    assert_eq!(assess(&fallen, &failing, None, 9, &t, 1).step, Step::Keep);
    assert_eq!(
        assess(&window(2), &failing, None, 9, &t, 1).step,
        Step::Keep
    );
}

#[test]
fn pressure_order_and_regression_statistics() {
    assert!(severity(Some(MemoryPressure::Critical)) > severity(Some(MemoryPressure::Warning)));
    assert!(severity(Some(MemoryPressure::Normal)) > severity(None));
    assert!(!elevated(Some(MemoryPressure::Normal)) && elevated(Some(MemoryPressure::Critical)));
    assert_eq!(regression_stats(&[]), (None, None));
    assert_eq!(Direction::Grow.as_str(), "grow");
    assert_eq!(Direction::Shrink.as_str(), "shrink");
    assert_eq!(confidence(0, &tuning()), 0.0);
    assert_eq!(permille(confidence(8, &tuning())), 1000);
}

/// POL-012 item 2 with SRS 11.6: a rollback restores at most one step inside
/// `[1, l0_bound]`, rises only with confidence on the same host profile and
/// never undoes an anomaly fallback.
#[test]
fn a_rollback_restores_one_step_within_the_bound_and_never_rises_on_low_confidence() {
    let t = tuning();
    let mut wide = window(2);
    wide.l0_bound = 4;
    assert_eq!(restore(&wide, 3, 1.0, true, &t, 0), 3);
    assert_eq!(restore(&wide, 4, 1.0, true, &t, 0), 3, "one step");
    assert_eq!(
        restore(&wide, 9, 1.0, true, &t, 0),
        3,
        "bound then one step"
    );
    assert_eq!(
        restore(&wide, 1, 0.0, false, &t, 0),
        1,
        "a lower target is safe"
    );
    let mut high = wide;
    high.size = 4;
    assert_eq!(restore(&high, 1, 1.0, true, &t, 0), 3, "one step down");
    assert_eq!(
        restore(&wide, 3, 0.5, true, &t, 0),
        2,
        "low confidence never rises"
    );
    assert_eq!(
        restore(&wide, 3, 1.0, false, &t, 0),
        2,
        "another host never rises"
    );
    assert_eq!(restore(&wide, 2, 1.0, true, &t, 0), 2);
    let mut fallen = wide;
    fallen.fallback = Some(FallbackReason::SwapGrowthRegression);
    assert_eq!(
        restore(&fallen, 3, 1.0, true, &t, 0),
        2,
        "the anomaly keeps L0"
    );
    let mut floor = wide;
    floor.size = 1;
    assert_eq!(restore(&floor, 0, 1.0, true, &t, 0), 1, "never below 1");
}

/// R-013 with SRS 11.6: inside `adaptive_interval_ms` of the window's last
/// change a rollback moves nothing, neither up nor down; at the interval it
/// moves one step again.
#[test]
fn a_rollback_inside_the_rate_limit_interval_keeps_the_window() {
    let t = tuning(); // adaptive_interval_ms 1000
    let mut changed = window(2);
    changed.l0_bound = 4;
    changed.last_change_at_ms = Some(5_000);
    assert_eq!(restore(&changed, 3, 1.0, true, &t, 5_999), 2, "no rise");
    assert_eq!(restore(&changed, 1, 1.0, true, &t, 5_000), 2, "no drop");
    assert_eq!(restore(&changed, 3, 1.0, true, &t, 4_000), 2, "clock back");
    assert_eq!(restore(&changed, 3, 1.0, true, &t, 6_000), 3);
    assert_eq!(restore(&changed, 1, 1.0, true, &t, 6_000), 1);
}

/// NFR-028: every power hold keeps a growth step pending, while a shrink
/// and the regression guard still apply; no hold grows as before.
#[test]
fn a_power_hold_keeps_growth_pending_and_still_shrinks() {
    use crate::learning::power::PowerHolds;
    let t = tuning();
    let grow = [clean(), clean()];
    for holds in [
        PowerHolds::new(true, false, false),
        PowerHolds::new(false, true, false),
        PowerHolds::new(false, false, true),
    ] {
        let a = assess_under(&window(1), &grow, None, 4, &t, 0, holds);
        assert_eq!(
            (a.step, a.pending),
            (Step::Keep, Some((Direction::Grow, 2))),
            "{holds:?}"
        );
        let mut wide = window(3);
        wide.l0_bound = 5;
        let shrink = [stressed(), stressed()];
        assert_eq!(
            assess_under(&wide, &shrink, None, 0, &t, 0, holds).step,
            Step::Shrink(2)
        );
    }
    let free = assess_under(&window(1), &grow, None, 4, &t, 0, PowerHolds::NONE);
    assert_eq!(free.step, Step::Grow(2));
}
