//! Phase 5 Lane C (NFR-028): the latest host power sample, taken by the
//! Meter worker on its existing cadence right after each native sample
//! (`NativeSource::power`), kept beside the latest snapshot (one value, no
//! history) and published to the learning hooks as
//! `arc_policy::learning::power` holds.
use arc_platform::power::PowerReading;
use arc_policy::learning::power::{self as hold, PowerHolds};

/// One power sample with its snapshot's wall-clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerSample {
    pub reading: PowerReading,
    /// The wall-clock time of the snapshot it was taken with; `None` when
    /// the wall clock was unavailable.
    pub sampled_at_ms: Option<u64>,
}

/// The learning holds of one reading: on battery, Low Power Mode on,
/// thermal pressure serious or critical.
pub fn holds(reading: &PowerReading) -> PowerHolds {
    let (battery, low_power, thermal) = reading.holds();
    PowerHolds::new(battery, low_power, thermal)
}

/// Validate one source reading and publish its holds. An invalid reading
/// is unsupported, never a guessed level.
pub(crate) fn accept(reading: PowerReading, sampled_at_ms: Option<u64>) -> PowerSample {
    let reading = if reading.is_valid() {
        reading
    } else {
        PowerReading::UNSUPPORTED
    };
    hold::publish(holds(&reading));
    PowerSample {
        reading,
        sampled_at_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_platform::power::{LowPowerMode, Source, Thermal};

    #[test]
    fn holds_follow_the_reading_and_invalid_readings_are_unsupported() {
        assert!(holds(&PowerReading::UNSUPPORTED).is_empty());
        let battery = PowerReading {
            source: Source::Battery,
            battery_percent: Some(55),
            low_power_mode: LowPowerMode::Off,
            thermal: Thermal::Nominal,
        };
        assert_eq!(holds(&battery), PowerHolds::new(true, false, false));
        let hot = PowerReading {
            source: Source::Ac,
            battery_percent: None,
            low_power_mode: LowPowerMode::Unsupported,
            thermal: Thermal::Serious,
        };
        assert_eq!(holds(&hot), PowerHolds::new(false, false, true));
        let invalid = PowerReading {
            battery_percent: Some(0),
            ..PowerReading::UNSUPPORTED
        };
        let accepted = accept(invalid, Some(7));
        assert_eq!(accepted.reading, PowerReading::UNSUPPORTED);
        assert_eq!(accepted.sampled_at_ms, Some(7));
    }
}
