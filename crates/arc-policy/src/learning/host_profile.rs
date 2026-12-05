//! Lane B (task-2b; POL-014 item 2): applying learned values across host
//! profiles. Pure: the daemon reads the OS (`arc-platform`) and passes a
//! plain [`HostProfile`] in; this module makes no OS call.
//!
//! Learned rows record the profile they were learned on. When the current
//! profile differs, a learned value is never applied unchanged and never
//! raises concurrency:
//! - on a host that is smaller in every dimension (cores and memory), a
//!   learned window is **rescaled** toward the learned value times the
//!   smaller of the two ratios (`host_profile_rescaled`), rounded down, at
//!   least 1;
//! - on any other different host (larger, or mixed), it is treated as **low
//!   confidence** (`host_profile_low_confidence`): a learned window is moved
//!   toward the static window (learned growth is not trusted there) and a
//!   learned reservation is raised to at least the static one in each
//!   dimension, so fewer jobs ever fit, never more.
//!
//! SRS 11.6 / R-013: a stored window reaches its [`Treatment::target`] by
//! [`Treatment::step`], at most one step down per `adaptive_interval_ms`
//! (measured from the window's last change); it never rises.
use super::{adaptive, HostProfile, LearningReason, PolicyTuning};
use arc_traffic::Resources;

/// How a learned value is applied on `current` when it was learned on
/// `learned`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Treatment {
    /// Same profile: applied as learned.
    Same,
    /// Every dimension is smaller: multiply by `ratio` in (0, 1).
    Rescale {
        ratio: f64,
    },
    LowConfidence,
}

impl Treatment {
    pub fn of(current: HostProfile, learned: HostProfile) -> Self {
        if current == learned {
            return Self::Same;
        }
        let cores = f64::from(current.logical_cores) / f64::from(learned.logical_cores.max(1));
        let memory = current.memory_bytes as f64 / learned.memory_bytes.max(1) as f64;
        if cores <= 1.0 && memory <= 1.0 {
            Self::Rescale {
                ratio: cores.min(memory),
            }
        } else {
            Self::LowConfidence
        }
    }

    /// The audit reason; `None` for [`Self::Same`].
    pub fn reason(self) -> Option<LearningReason> {
        match self {
            Self::Same => None,
            Self::Rescale { .. } => Some(LearningReason::HostProfileRescaled),
            Self::LowConfidence => Some(LearningReason::HostProfileLowConfidence),
        }
    }

    /// The window a `learned` window is moved toward on this host, in
    /// `[1, l0_bound]` and never above `learned`. A stored window reaches it
    /// only by [`Self::step`].
    pub fn target(self, learned: u32, static_window: u32, l0_bound: u32) -> u32 {
        let learned = learned.clamp(1, l0_bound.max(1));
        let applied = match self {
            Self::Same => learned,
            Self::Rescale { ratio } => (f64::from(learned) * ratio).floor() as u32,
            Self::LowConfidence => learned.min(static_window),
        };
        applied.clamp(1, learned)
    }

    /// One host-profile change of a stored `window` whose learned value is
    /// `anchor`: at most one step down toward [`Self::target`], and only when
    /// the window rested `adaptive_interval_ms` since its last change; inside
    /// the interval, in its anomaly fallback, at its target or on the same
    /// profile it stays where it is. It never rises.
    pub fn step(
        self,
        window: &adaptive::Window,
        anchor: u32,
        tuning: &PolicyTuning,
        now_ms: u64,
    ) -> u32 {
        let size = window.size.clamp(1, window.l0_bound.max(1));
        if self == Self::Same {
            return size;
        }
        let target = self
            .target(anchor, window.static_window, window.l0_bound)
            .min(size);
        // No confidence and another profile: `restore` only ever moves down.
        adaptive::restore(window, target, 0.0, false, tuning, now_ms)
    }

    /// A learned reservation applied on this host: never below the static
    /// reservation in any dimension unless the profile is the same.
    pub fn reservation(self, learned: Resources, static_reservation: Resources) -> Resources {
        match self {
            Self::Same => learned,
            Self::Rescale { .. } | Self::LowConfidence => Resources {
                cpu_millis: learned.cpu_millis.max(static_reservation.cpu_millis),
                memory_bytes: learned.memory_bytes.max(static_reservation.memory_bytes),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn profile(logical_cores: u32, memory_gib: u64) -> HostProfile {
        HostProfile {
            logical_cores,
            memory_bytes: memory_gib * GIB,
        }
    }

    #[test]
    fn a_smaller_host_rescales_and_any_other_difference_is_low_confidence() {
        let learned = profile(8, 16);
        assert_eq!(Treatment::of(learned, learned), Treatment::Same);
        assert_eq!(
            Treatment::of(profile(4, 16), learned),
            Treatment::Rescale { ratio: 0.5 }
        );
        assert_eq!(
            Treatment::of(profile(4, 4), learned),
            Treatment::Rescale { ratio: 0.25 }
        );
        assert_eq!(
            Treatment::of(profile(16, 32), learned),
            Treatment::LowConfidence
        );
        assert_eq!(
            Treatment::of(profile(4, 32), learned),
            Treatment::LowConfidence
        );
        assert_eq!(Treatment::Same.reason(), None);
        assert_eq!(
            Treatment::of(profile(4, 8), learned).reason(),
            Some(LearningReason::HostProfileRescaled)
        );
        assert_eq!(
            Treatment::LowConfidence.reason(),
            Some(LearningReason::HostProfileLowConfidence)
        );
    }

    fn stored(size: u32, last_change_at_ms: Option<u64>) -> adaptive::Window {
        adaptive::Window {
            size,
            l0_bound: 4,
            static_window: 1,
            last_change_at_ms,
            last_reason: Some(LearningReason::WindowGrown),
            fallback: None,
            previous_failure_rate: None,
            previous_swap_growth_bytes: None,
        }
    }

    #[test]
    fn a_different_profile_never_applies_unchanged_growth_or_raises_concurrency() {
        let half = Treatment::Rescale { ratio: 0.5 };
        assert_eq!(half.target(4, 1, 4), 2);
        assert_eq!(half.target(3, 1, 4), 1);
        assert_eq!(half.target(1, 1, 4), 1);
        // Low confidence: learned growth is not trusted; a shrink stays.
        assert_eq!(Treatment::LowConfidence.target(3, 1, 4), 1);
        assert_eq!(Treatment::LowConfidence.target(1, 2, 4), 1);
        for treatment in [half, Treatment::LowConfidence, Treatment::Same] {
            for learned in 1..=4 {
                let applied = treatment.target(learned, 1, 4);
                assert!((1..=learned).contains(&applied), "{treatment:?} {learned}");
            }
        }
        // A learned reservation smaller than the static one would admit more
        // jobs: on a different host the static one is kept.
        let learned = Resources {
            cpu_millis: 500,
            memory_bytes: 3 * GIB,
        };
        let fixed = Resources {
            cpu_millis: 1000,
            memory_bytes: GIB,
        };
        let applied = Treatment::LowConfidence.reservation(learned, fixed);
        assert_eq!((applied.cpu_millis, applied.memory_bytes), (1000, 3 * GIB));
        assert_eq!(Treatment::Same.reservation(learned, fixed), learned);
        assert_eq!(half.reservation(learned, fixed), applied);
    }

    /// SRS 11.6 / R-013 (QA B2): a host-profile change moves a stored window
    /// one step per `adaptive_interval_ms` toward its target, never the
    /// multi-step floor at once, and never inside the interval.
    #[test]
    fn a_host_profile_change_moves_one_step_per_interval_toward_its_target() {
        let tuning = PolicyTuning {
            adaptive_interval_ms: 100,
            ..PolicyTuning::default()
        };
        let half = Treatment::Rescale { ratio: 0.5 };
        // 4 at ratio 0.5 targets 2: the first step is 3, not 2.
        assert_eq!(half.step(&stored(4, Some(0)), 4, &tuning, 100), 3);
        assert_eq!(half.step(&stored(4, None), 4, &tuning, 0), 3);
        // Inside the interval of the last change it stays.
        assert_eq!(half.step(&stored(4, Some(0)), 4, &tuning, 99), 4);
        assert_eq!(half.step(&stored(3, Some(100)), 4, &tuning, 199), 3);
        // The next interval: one more step, to the target, which holds.
        assert_eq!(half.step(&stored(3, Some(100)), 4, &tuning, 200), 2);
        assert_eq!(half.step(&stored(2, Some(200)), 4, &tuning, 10_000), 2);
        // Low confidence on a larger host: 3 toward the static 1, one step.
        let low = Treatment::LowConfidence;
        assert_eq!(low.step(&stored(3, Some(0)), 3, &tuning, 100), 2);
        assert_eq!(low.step(&stored(2, Some(100)), 3, &tuning, 150), 2);
        assert_eq!(low.step(&stored(2, Some(100)), 3, &tuning, 200), 1);
        // A tiny host targets 1 from 4: still one step at a time.
        let tiny = Treatment::Rescale { ratio: 0.01 };
        assert_eq!(tiny.step(&stored(4, Some(0)), 4, &tuning, 100), 3);
        // Never rises (a window below its target stays), never moves in an
        // anomaly fallback or on the same profile.
        assert_eq!(half.step(&stored(1, Some(0)), 4, &tuning, 100), 1);
        let mut fallback = stored(3, Some(0));
        fallback.fallback = Some(crate::learning::FallbackReason::FailureRateRegression);
        assert_eq!(half.step(&fallback, 3, &tuning, 100), 3);
        assert_eq!(
            Treatment::Same.step(&stored(3, Some(0)), 4, &tuning, 100),
            3
        );
        for treatment in [half, low, tiny] {
            for size in 1..=4 {
                for anchor in 1..=4 {
                    let after = treatment.step(&stored(size, None), anchor, &tuning, 0);
                    assert!(after <= size && size - after <= 1 && after >= 1);
                }
            }
        }
    }
}
