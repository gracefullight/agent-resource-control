//! Lane B (task-2b; POL-011, POL-012 item 1): the constrained bandit and its
//! budget. Pure rules: storage (`arc_storage::learning::exploration`) feeds
//! the recorded state in and persists the decision.
//!
//! An alternative window is chosen only inside the declared safe region:
//! - the window stays in `[1, l0_window_bound]` and is exactly one step from
//!   the learned window (never a jump);
//! - `learning.enabled` ON (and `traffic.adaptive` ON: the caller runs only
//!   then);
//! - confidence strictly above `PolicyTuning::exploration_confidence_threshold`
//!   on this host's profile (low confidence never explores, so it never
//!   raises concurrency);
//! - the regression guard passing (a window in its L0 fallback never
//!   explores);
//! - memory pressure Normal: Warning, Critical or an unknown reading refuses;
//! - the rate limit (R-013, SRS 11.6 "no oscillation"): only from a rested
//!   window (its last change at least `adaptive_interval_ms` ago) and at most
//!   once per signature per `adaptive_interval_ms`; inside the interval the
//!   choice is not eligible, so the window never moves twice in one interval.
//!
//! A power hold (NFR-028: on battery, Low Power Mode, serious thermal
//! pressure) pauses an otherwise eligible exploration: it is refused with
//! the hold's name. A spent `exploration_budget` refuses with `budget_exhausted`. Choices come
//! from an in-crate SplitMix64 generator seeded by `exploration_seed` (no
//! `rand` crate); its state after each decision is stored, so a run replays.
//! Nothing here signals or stops a job.
use super::{power::PowerHold, PolicyTuning};
use arc_core::meter::MemoryPressure;

/// SplitMix64 (Steele, Lea, Flood 2014): a 64-bit deterministic generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    pub const fn new(state: u64) -> Self {
        Self(state)
    }
    pub const fn state(self) -> u64 {
        self.0
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// The stored generator state: 16 lowercase hex digits.
pub fn encode_state(state: u64) -> String {
    format!("{state:016x}")
}

pub fn decode_state(text: &str) -> Option<u64> {
    (text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u64::from_str_radix(text, 16).ok())
        .flatten()
}

/// The windows one step from `base` inside `[1, l0_bound]`, ascending.
pub fn alternatives(base: u32, l0_bound: u32) -> Vec<u32> {
    let base = base.clamp(1, l0_bound.max(1));
    [base.checked_sub(1), base.checked_add(1)]
        .into_iter()
        .flatten()
        .filter(|w| (1..=l0_bound).contains(w))
        .collect()
}

/// The recorded facts of one exploration decision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    /// The learned (or static) window the decision would otherwise use.
    pub base: u32,
    pub l0_bound: u32,
    pub pressure: Option<MemoryPressure>,
    /// Confidence in [0, 1] of the signature on this host's profile.
    pub confidence: f64,
    /// The regression guard passes: the window is not in its L0 fallback.
    pub guard_passing: bool,
    pub learning_active: bool,
    /// Explorations left in the budget.
    pub budget_left: u32,
    /// The decision time and the signature's last window change and last
    /// exploration (`None`: never), all in ms on the daemon clock.
    pub now_ms: u64,
    pub last_change_at_ms: Option<u64>,
    pub last_explored_at_ms: Option<u64>,
    /// The current power hold (NFR-028); `None` on AC with no other hold.
    pub power: Option<PowerHold>,
}

impl Region {
    /// Both the window's last change and the signature's last exploration
    /// are at least `adaptive_interval_ms` old.
    pub fn rested(&self, tuning: &PolicyTuning) -> bool {
        let interval = tuning.adaptive_interval_ms;
        [self.last_change_at_ms, self.last_explored_at_ms]
            .into_iter()
            .flatten()
            .all(|at| self.now_ms.saturating_sub(at) >= interval)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Memory pressure was not Normal (Warning, Critical or unknown).
    Pressure(Option<MemoryPressure>),
    /// Paused by a power hold (NFR-028).
    Power(PowerHold),
    BudgetExhausted,
}

impl Refusal {
    /// `policy_explorations.refused_reason`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pressure(Some(MemoryPressure::Warning)) => "pressure_warning",
            Self::Pressure(Some(MemoryPressure::Critical)) => "pressure_critical",
            Self::Pressure(_) => "pressure_unknown",
            Self::Power(hold) => hold.as_str(),
            Self::BudgetExhausted => "budget_exhausted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Outside the safe region's preconditions (learning OFF, low
    /// confidence, guard failing, no budget configured, no alternative,
    /// inside the rate-limit interval):
    /// nothing is explored or recorded.
    NotEligible,
    /// Eligible but refused; recorded and audited.
    Refused(Refusal),
    /// Explore `window`; `state` is the generator state after the choice.
    Explore { window: u32, state: u64 },
}

/// Decide one exploration from the recorded `region` and generator `state`.
pub fn decide(region: &Region, tuning: &PolicyTuning, state: u64) -> Choice {
    let options = alternatives(region.base, region.l0_bound);
    if !region.learning_active
        || tuning.exploration_budget == 0
        || !region.guard_passing
        || region.confidence.is_nan()
        || region.confidence <= tuning.exploration_confidence_threshold
        || options.is_empty()
        || !region.rested(tuning)
    {
        return Choice::NotEligible;
    }
    if region.pressure != Some(MemoryPressure::Normal) {
        return Choice::Refused(Refusal::Pressure(region.pressure));
    }
    if let Some(hold) = region.power {
        return Choice::Refused(Refusal::Power(hold));
    }
    if region.budget_left == 0 {
        return Choice::Refused(Refusal::BudgetExhausted);
    }
    let mut generator = SplitMix64::new(state);
    let pick = generator.next_u64() % options.len() as u64;
    Choice::Explore {
        window: options[pick as usize],
        state: generator.state(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region() -> Region {
        Region {
            base: 2,
            l0_bound: 4,
            pressure: Some(MemoryPressure::Normal),
            confidence: 1.0,
            guard_passing: true,
            learning_active: true,
            budget_left: 2,
            now_ms: 1_000_000,
            last_change_at_ms: None,
            last_explored_at_ms: None,
            power: None,
        }
    }

    #[test]
    fn splitmix64_matches_the_reference_sequence_and_the_state_round_trips() {
        // Reference values of SplitMix64 seeded with 0.
        let mut generator = SplitMix64::new(0);
        assert_eq!(generator.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(generator.next_u64(), 0x6E78_9E6A_A1B9_65F4);
        let text = encode_state(generator.state());
        assert_eq!(text.len(), 16);
        assert_eq!(decode_state(&text), Some(generator.state()));
        assert_eq!(decode_state("xyz"), None);
        assert_eq!(decode_state("000000000000000G"), None);
    }

    #[test]
    fn alternatives_are_one_step_inside_the_l0_bound() {
        assert_eq!(alternatives(2, 4), [1, 3]);
        assert_eq!(alternatives(1, 4), [2]);
        assert_eq!(alternatives(4, 4), [3]);
        assert!(alternatives(1, 1).is_empty());
        // A base above the bound is clamped first.
        assert_eq!(alternatives(9, 3), [2]);
    }

    #[test]
    fn exploration_stays_in_the_safe_region_and_is_seeded() {
        let tuning = PolicyTuning {
            exploration_confidence_threshold: 0.5,
            ..PolicyTuning::default()
        };
        let seed = tuning.exploration_seed;
        let Choice::Explore { window, state } = decide(&region(), &tuning, seed) else {
            panic!("eligible region must explore");
        };
        assert!(window == 1 || window == 3);
        assert_eq!(
            decide(&region(), &tuning, seed),
            decide(&region(), &tuning, seed)
        );
        let mut replay = SplitMix64::new(seed);
        let expected = [1, 3][(replay.next_u64() % 2) as usize];
        assert_eq!((window, state), (expected, replay.state()));
        for pressure in [
            Some(MemoryPressure::Warning),
            Some(MemoryPressure::Critical),
            None,
        ] {
            let refused = decide(
                &Region {
                    pressure,
                    ..region()
                },
                &tuning,
                seed,
            );
            assert_eq!(refused, Choice::Refused(Refusal::Pressure(pressure)));
        }
        let spent = Region {
            budget_left: 0,
            ..region()
        };
        assert_eq!(
            decide(&spent, &tuning, seed),
            Choice::Refused(Refusal::BudgetExhausted)
        );
        for not in [
            Region {
                learning_active: false,
                ..region()
            },
            Region {
                guard_passing: false,
                ..region()
            },
            Region {
                confidence: 0.5,
                ..region()
            },
            Region {
                confidence: f64::NAN,
                ..region()
            },
            Region {
                base: 1,
                l0_bound: 1,
                ..region()
            },
        ] {
            assert_eq!(decide(&not, &tuning, seed), Choice::NotEligible, "{not:?}");
        }
        let off = PolicyTuning {
            exploration_budget: 0,
            ..tuning
        };
        assert_eq!(decide(&region(), &off, seed), Choice::NotEligible);
        assert_eq!(Refusal::BudgetExhausted.as_str(), "budget_exhausted");
        assert_eq!(
            Refusal::Pressure(Some(MemoryPressure::Critical)).as_str(),
            "pressure_critical"
        );
    }

    /// SRS 11.6 / R-013: inside `adaptive_interval_ms` of the window's last
    /// change, or of the signature's last exploration, nothing is explored
    /// (not even refused), so the window never moves twice in one interval;
    /// exactly at the interval it is eligible again.
    #[test]
    fn exploration_waits_a_full_interval_after_a_window_change_or_an_exploration() {
        let tuning = PolicyTuning {
            exploration_confidence_threshold: 0.5,
            adaptive_interval_ms: 600_000,
            ..PolicyTuning::default()
        };
        let seed = tuning.exploration_seed;
        let now = region().now_ms;
        for (change, explored) in [
            (Some(now - 1), None),
            (None, Some(now - 599_999)),
            (Some(now), Some(now - 600_000)),
            (Some(now - 600_000), Some(now - 1)),
        ] {
            let inside = Region {
                last_change_at_ms: change,
                last_explored_at_ms: explored,
                ..region()
            };
            assert!(!inside.rested(&tuning), "{inside:?}");
            assert_eq!(decide(&inside, &tuning, seed), Choice::NotEligible);
            // Pressure or a spent budget inside the interval records nothing.
            for blocked in [
                Region {
                    pressure: Some(MemoryPressure::Critical),
                    ..inside
                },
                Region {
                    budget_left: 0,
                    ..inside
                },
            ] {
                assert_eq!(decide(&blocked, &tuning, seed), Choice::NotEligible);
            }
        }
        let rested = Region {
            last_change_at_ms: Some(now - 600_000),
            last_explored_at_ms: Some(now - 600_001),
            ..region()
        };
        assert!(rested.rested(&tuning));
        assert!(matches!(
            decide(&rested, &tuning, seed),
            Choice::Explore { .. }
        ));
        // A clock that went backwards is never rested.
        let backwards = Region {
            last_change_at_ms: Some(now + 5),
            ..region()
        };
        assert_eq!(decide(&backwards, &tuning, seed), Choice::NotEligible);
    }

    #[test]
    fn a_power_hold_pauses_an_eligible_exploration_with_its_reason() {
        let tuning = PolicyTuning {
            exploration_confidence_threshold: 0.5,
            ..PolicyTuning::default()
        };
        let seed = tuning.exploration_seed;
        for hold in PowerHold::ALL {
            let held = Region {
                power: Some(hold),
                ..region()
            };
            let choice = decide(&held, &tuning, seed);
            assert_eq!(choice, Choice::Refused(Refusal::Power(hold)));
            assert_eq!(Refusal::Power(hold).as_str(), hold.as_str());
            // Not eligible stays not eligible: nothing is recorded.
            let low = Region {
                confidence: 0.0,
                ..held
            };
            assert_eq!(decide(&low, &tuning, seed), Choice::NotEligible);
        }
        assert!(matches!(
            decide(&region(), &tuning, seed),
            Choice::Explore { .. }
        ));
    }
}
