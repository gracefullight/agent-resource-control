//! Phase 5 Lane C (NFR-028; SRS L2452, §11.6 Safety Envelope): the host
//! power state as a learning input.
//!
//! On battery, in Low Power Mode or under serious (or critical) thermal
//! pressure, learned concurrency is held: an adaptive window is not grown
//! (`adaptive::assess`), exploration pauses (`explore::decide`, recorded as
//! `policy_explorations.refused_reason`) and each learned decision records
//! its [`PowerHold`] as `power_reason` (migration 0022). The names are
//! `arc_ipc::power::PowerReason`'s, in the same order.
//!
//! The daemon's Meter worker publishes the latest sample's holds after each
//! sample ([`publish`]); the learning hooks read them ([`current`]) only
//! while `learning.enabled` is ON, so Learning OFF freezes this input like
//! every other learned update. Nothing is published before the first
//! sample: no hold, never a guessed one. A source without power input
//! publishes no hold.
use std::sync::atomic::{AtomicU8, Ordering};

/// Why learned growth and exploration are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PowerHold {
    OnBattery,
    LowPowerMode,
    ThermalSerious,
}

impl PowerHold {
    pub const ALL: [Self; 3] = [Self::OnBattery, Self::LowPowerMode, Self::ThermalSerious];

    /// The stored `power_reason` / `refused_reason` text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OnBattery => "on_battery",
            Self::LowPowerMode => "low_power_mode",
            Self::ThermalSerious => "thermal_serious",
        }
    }

    const fn bit(self) -> u8 {
        match self {
            Self::OnBattery => 1,
            Self::LowPowerMode => 2,
            Self::ThermalSerious => 4,
        }
    }
}

/// The set of holds of one power sample.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PowerHolds(u8);

impl PowerHolds {
    pub const NONE: Self = Self(0);

    pub const fn new(on_battery: bool, low_power_mode: bool, thermal_serious: bool) -> Self {
        let battery = if on_battery {
            PowerHold::OnBattery.bit()
        } else {
            0
        };
        let low = if low_power_mode {
            PowerHold::LowPowerMode.bit()
        } else {
            0
        };
        let hot = if thermal_serious {
            PowerHold::ThermalSerious.bit()
        } else {
            0
        };
        Self(battery | low | hot)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, hold: PowerHold) -> bool {
        self.0 & hold.bit() != 0
    }

    /// The recorded reason: the first hold in [`PowerHold::ALL`] order.
    pub fn primary(self) -> Option<PowerHold> {
        PowerHold::ALL.into_iter().find(|hold| self.contains(*hold))
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Publish the latest power sample's holds (the Meter worker, each sample).
pub fn publish(holds: PowerHolds) {
    CURRENT.store(holds.0, Ordering::Release);
}

/// The latest published holds; none before the first sample.
pub fn current() -> PowerHolds {
    PowerHolds(CURRENT.load(Ordering::Acquire) & 7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_name_the_stable_reasons_in_order() {
        assert!(PowerHolds::NONE.is_empty());
        assert_eq!(PowerHolds::NONE.primary(), None);
        let all = PowerHolds::new(true, true, true);
        assert_eq!(all.primary(), Some(PowerHold::OnBattery));
        assert!(PowerHold::ALL.iter().all(|hold| all.contains(*hold)));
        let thermal = PowerHolds::new(false, false, true);
        assert_eq!(thermal.primary(), Some(PowerHold::ThermalSerious));
        assert!(!thermal.contains(PowerHold::OnBattery));
        assert_eq!(
            PowerHolds::new(false, true, true).primary(),
            Some(PowerHold::LowPowerMode)
        );
        assert_eq!(
            PowerHold::ALL.map(PowerHold::as_str),
            ["on_battery", "low_power_mode", "thermal_serious"]
        );
    }
}
