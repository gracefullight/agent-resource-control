//! Lane A (task-2a; POL-008, TRF-010): pure rules of the learned foreground
//! preference, the headroom kept for verified foreground work.
//!
//! The headroom is permille of the static CPU and memory budgets, in
//! `[0, PolicyTuning::foreground_bound_permille]`; 0 is the L0 value. While
//! it is above 0, a job that is not verified foreground is admitted as if
//! its class reservation were larger by the kept amount (capped at the
//! budget, so an idle host still admits it): the kept capacity stays free
//! for verified foreground work while other jobs run. The headroom only
//! ever lowers concurrency below L0, never raises it.
//!
//! Adjustment from recorded observations ([`ForegroundState::observe`]):
//! the queue wait of each completed verified-foreground job (`Wait`) and the
//! host memory pressure of each running-job sample (`Pressure`).
//! - Below `foreground_min_samples` foreground waits (low confidence) the
//!   headroom never changes, in either direction.
//! - At most one step of `foreground_step_permille` per
//!   `foreground_interval_ms`, and never outside `[0, bound]`.
//! - Raise when Warning or Critical pressure was observed since the last
//!   step, or more foreground jobs waited than started at once; lower when
//!   more started at once, under no pressure.
//! - Anomaly: once a raised headroom has `foreground_min_samples` new
//!   foreground waits and the wait estimate grew beyond its value at the
//!   step, the headroom returns to L0 with `foreground_wait_regression`.
//!
//! The caller applies observations only while `learning.enabled` is ON
//! (frozen while OFF). Nothing here admits under Critical pressure (the
//! memory hold runs first) or signals a running job.
use super::{FallbackReason, LearningReason, PolicyTuning};
use arc_core::meter::MemoryPressure;
use arc_traffic::{Policy, Resources};

/// The `policy_foreground_state.scope` of the host-wide headroom.
pub const SCOPE: &str = "host";

/// The learned foreground state. `Default` is L0 with no observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ForegroundState {
    pub headroom_permille: u32,
    /// Recorded verified-foreground waits.
    pub sample_count: u64,
    /// EWMA of the verified-foreground queue wait, ms.
    pub wait_estimate_ms: Option<u64>,
    /// The highest pressure observed since the last step.
    pub pressure: Option<MemoryPressure>,
    pub fallback_reason: Option<FallbackReason>,
    pub last_step_at_ms: Option<u64>,
    /// Foreground waits since the last step: all, waited (> 0 ms), at once.
    pub since_step: u64,
    pub waited_since_step: u64,
    pub immediate_since_step: u64,
    /// The wait estimate when the last step was taken.
    pub wait_at_step_ms: Option<u64>,
}

/// One recorded observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Observation {
    /// A completed verified-foreground job's queue wait, ms.
    Wait { ms: u64 },
    /// A running job's sample was taken under this host pressure.
    Pressure(MemoryPressure),
}

/// One audited headroom change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub reason: LearningReason,
    pub before_permille: u32,
    pub after_permille: u32,
    /// The pressure observed since the previous step, before the reset.
    pub pressure: Option<MemoryPressure>,
    pub fallback_reason: Option<FallbackReason>,
}

fn rank(pressure: Option<MemoryPressure>) -> u8 {
    match pressure {
        None => 0,
        Some(MemoryPressure::Normal) => 1,
        Some(MemoryPressure::Warning) => 2,
        Some(MemoryPressure::Critical) => 3,
    }
}

impl ForegroundState {
    /// Thousandths of the confidence: the recorded waits over the minimum.
    pub fn confidence_permille(&self, tuning: &PolicyTuning) -> u32 {
        let min = u64::from(tuning.foreground_min_samples.max(1));
        u32::try_from(self.sample_count.saturating_mul(1000) / min)
            .unwrap_or(u32::MAX)
            .min(1000)
    }

    pub fn is_confident(&self, tuning: &PolicyTuning) -> bool {
        self.sample_count >= u64::from(tuning.foreground_min_samples)
    }

    /// The headroom in force: never above the tuning's L0 bound.
    pub fn effective_permille(&self, tuning: &PolicyTuning) -> u32 {
        self.headroom_permille.min(tuning.foreground_bound_permille)
    }

    fn reset_step(&mut self, now_ms: u64) {
        self.last_step_at_ms = Some(now_ms);
        self.since_step = 0;
        self.waited_since_step = 0;
        self.immediate_since_step = 0;
        self.pressure = None;
        self.wait_at_step_ms = self.wait_estimate_ms;
    }

    /// Fold one observation and take at most one step (see module docs).
    pub fn observe(
        &mut self,
        observation: Observation,
        tuning: &PolicyTuning,
        now_ms: u64,
    ) -> Option<Change> {
        match observation {
            Observation::Wait { ms } => {
                self.sample_count = self.sample_count.saturating_add(1);
                self.since_step = self.since_step.saturating_add(1);
                if ms > 0 {
                    self.waited_since_step = self.waited_since_step.saturating_add(1);
                } else {
                    self.immediate_since_step = self.immediate_since_step.saturating_add(1);
                }
                let alpha = tuning.ewma_alpha;
                self.wait_estimate_ms = Some(match self.wait_estimate_ms {
                    None => ms,
                    Some(previous) => {
                        (alpha * ms as f64 + (1.0 - alpha) * previous as f64).round() as u64
                    }
                });
            }
            Observation::Pressure(pressure) => {
                if rank(Some(pressure)) > rank(self.pressure) {
                    self.pressure = Some(pressure);
                }
            }
        }
        let before = self.headroom_permille.min(tuning.foreground_bound_permille);
        let pressure = self.pressure;
        let min = u64::from(tuning.foreground_min_samples);
        if before > 0
            && self.since_step >= min
            && self
                .wait_at_step_ms
                .is_some_and(|at| self.wait_estimate_ms.is_some_and(|now| now > at))
        {
            self.headroom_permille = 0;
            self.fallback_reason = Some(FallbackReason::ForegroundWaitRegression);
            self.reset_step(now_ms);
            return Some(Change {
                reason: LearningReason::FallbackL0,
                before_permille: before,
                after_permille: 0,
                pressure,
                fallback_reason: self.fallback_reason,
            });
        }
        if !self.is_confident(tuning) {
            return None;
        }
        if self
            .last_step_at_ms
            .is_some_and(|at| now_ms < at.saturating_add(tuning.foreground_interval_ms))
        {
            return None;
        }
        let raise = rank(pressure) >= rank(Some(MemoryPressure::Warning))
            || self.waited_since_step > self.immediate_since_step;
        let lower = !raise && self.immediate_since_step > self.waited_since_step;
        let step = tuning.foreground_step_permille;
        let after = if raise {
            before
                .saturating_add(step)
                .min(tuning.foreground_bound_permille)
        } else if lower {
            before.saturating_sub(step)
        } else {
            before
        };
        if after == before {
            return None;
        }
        self.headroom_permille = after;
        self.fallback_reason = None;
        self.reset_step(now_ms);
        Some(Change {
            reason: if after > before {
                LearningReason::ForegroundHeadroomRaised
            } else {
                LearningReason::ForegroundHeadroomLowered
            },
            before_permille: before,
            after_permille: after,
            pressure,
            fallback_reason: None,
        })
    }
}

/// The capacity `headroom_permille` keeps out of the static budgets.
pub fn kept(static_policy: &Policy, headroom_permille: u32) -> Resources {
    let part = |budget: u64| {
        u64::try_from(u128::from(budget) * u128::from(headroom_permille.min(1000)) / 1000)
            .unwrap_or(budget)
    };
    Resources {
        cpu_millis: part(static_policy.budget.cpu_millis),
        memory_bytes: part(static_policy.budget.memory_bytes),
    }
}

/// `policy` as a job that is not verified foreground is decided under:
/// every class reservation larger by `kept`, capped at the budget. Windows
/// and budgets are unchanged, so the result validates whenever `policy`
/// does, and never admits more than `policy`.
pub fn keep_headroom(policy: &Policy, kept: Resources) -> Policy {
    let mut kept_policy = *policy;
    let budget = policy.budget;
    for class in [
        &mut kept_policy.build,
        &mut kept_policy.test,
        &mut kept_policy.lint,
        &mut kept_policy.typecheck,
    ] {
        let reservation = &mut class.reservation;
        reservation.cpu_millis = reservation
            .cpu_millis
            .saturating_add(kept.cpu_millis)
            .min(budget.cpu_millis.max(reservation.cpu_millis));
        reservation.memory_bytes = reservation
            .memory_bytes
            .saturating_add(kept.memory_bytes)
            .min(budget.memory_bytes.max(reservation.memory_bytes));
    }
    kept_policy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning() -> PolicyTuning {
        PolicyTuning {
            foreground_step_permille: 100,
            foreground_bound_permille: 200,
            foreground_interval_ms: 1_000,
            foreground_min_samples: 2,
            ..PolicyTuning::default()
        }
    }

    #[test]
    fn low_confidence_never_changes_the_headroom_in_either_direction() {
        let t = tuning();
        let mut state = ForegroundState::default();
        assert_eq!(state.observe(Observation::Wait { ms: 50 }, &t, 10), None);
        assert_eq!(
            state.observe(Observation::Pressure(MemoryPressure::Critical), &t, 20),
            None
        );
        assert_eq!(state.headroom_permille, 0);
        assert_eq!(state.confidence_permille(&t), 500);
        state.headroom_permille = 100;
        state.sample_count = 0;
        assert_eq!(state.observe(Observation::Wait { ms: 0 }, &t, 30), None);
        assert_eq!(state.headroom_permille, 100);
    }

    #[test]
    fn one_step_per_interval_inside_the_bound_and_lower_without_pressure() {
        let t = tuning();
        let mut state = ForegroundState {
            sample_count: 2,
            ..ForegroundState::default()
        };
        let raise = state
            .observe(Observation::Pressure(MemoryPressure::Warning), &t, 100)
            .unwrap();
        assert_eq!(raise.reason, LearningReason::ForegroundHeadroomRaised);
        assert_eq!((raise.before_permille, raise.after_permille), (0, 100));
        assert_eq!(raise.pressure, Some(MemoryPressure::Warning));
        // Inside the interval: no second step.
        assert_eq!(
            state.observe(Observation::Pressure(MemoryPressure::Critical), &t, 500),
            None
        );
        let second = state
            .observe(Observation::Pressure(MemoryPressure::Warning), &t, 1_100)
            .unwrap();
        assert_eq!(second.after_permille, 200);
        let lower = state
            .observe(Observation::Wait { ms: 0 }, &t, 10_000)
            .unwrap();
        assert_eq!(lower.reason, LearningReason::ForegroundHeadroomLowered);
        assert_eq!(lower.after_permille, 100);
        let again = state
            .observe(Observation::Pressure(MemoryPressure::Warning), &t, 20_000)
            .unwrap();
        assert_eq!(again.after_permille, 200);
        // At the bound: no change, whatever is observed.
        assert_eq!(
            state.observe(Observation::Pressure(MemoryPressure::Critical), &t, 30_000),
            None
        );
        assert_eq!(state.headroom_permille, 200);
    }

    #[test]
    fn a_grown_foreground_wait_after_a_step_returns_to_l0_with_its_reason() {
        let t = PolicyTuning {
            foreground_min_samples: 1,
            ..tuning()
        };
        let mut state = ForegroundState::default();
        assert_eq!(state.observe(Observation::Wait { ms: 0 }, &t, 1), None);
        let raise = state
            .observe(Observation::Pressure(MemoryPressure::Warning), &t, 2)
            .unwrap();
        assert_eq!(raise.after_permille, 100);
        assert_eq!(state.wait_at_step_ms, Some(0));
        let fallback = state.observe(Observation::Wait { ms: 40 }, &t, 3).unwrap();
        assert_eq!(fallback.reason, LearningReason::FallbackL0);
        assert_eq!(
            (fallback.before_permille, fallback.after_permille),
            (100, 0)
        );
        assert_eq!(
            fallback.fallback_reason,
            Some(FallbackReason::ForegroundWaitRegression)
        );
        assert_eq!(state.headroom_permille, 0);
    }

    #[test]
    fn kept_headroom_never_admits_more_and_still_validates() {
        let policy = Policy::default();
        let kept = kept(&policy, 250);
        assert_eq!(kept.cpu_millis, 500);
        let headroomed = keep_headroom(&policy, kept);
        assert!(headroomed.validate().is_ok());
        assert_eq!(headroomed.test.reservation.cpu_millis, 1_500);
        // Capped at the budget: an idle host still admits a build.
        assert_eq!(headroomed.build.reservation.cpu_millis, 2_000);
        assert_eq!(headroomed.build.window, policy.build.window);
        assert_eq!(headroomed.budget, policy.budget);
        assert_eq!(keep_headroom(&policy, super::kept(&policy, 0)), policy);
    }
}
