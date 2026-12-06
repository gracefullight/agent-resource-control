//! The host power state (Phase 5 Lane C; NFR-028, SRS L2452): AC or battery,
//! the internal battery's charge, Low Power Mode and thermal pressure.
//!
//! [`read`] is the native reader (macOS: `power/macos.rs`); every other OS
//! reports [`PowerReading::UNSUPPORTED`]. Missing hardware or an API the OS
//! does not offer is `Unsupported` (or an absent battery level), never `0`.
//! The daemon's sampler calls it on its existing cadence through
//! `NativeSource::power`; mapping to the wire (`arc_ipc::power`) and to the
//! learning hold belongs to the daemon and the meter.
#[cfg(target_os = "macos")]
#[path = "power/macos.rs"]
mod macos;

/// Where the host draws power from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Ac,
    Battery,
    Unsupported,
}

/// The OS Low Power Mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LowPowerMode {
    On,
    Off,
    Unsupported,
}

/// The OS thermal pressure level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Thermal {
    Nominal,
    Moderate,
    Serious,
    Critical,
    Unsupported,
}

/// One native power reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerReading {
    pub source: Source,
    /// The internal battery's charge in 0..=100; `None` without a battery
    /// or when the level cannot be read. Never `Some(0)` for "no battery".
    pub battery_percent: Option<u8>,
    pub low_power_mode: LowPowerMode,
    pub thermal: Thermal,
}

impl PowerReading {
    /// Nothing is known: the reading of an OS or source without power input.
    pub const UNSUPPORTED: Self = Self {
        source: Source::Unsupported,
        battery_percent: None,
        low_power_mode: LowPowerMode::Unsupported,
        thermal: Thermal::Unsupported,
    };

    /// A level is in 0..=100 and only accompanies a known source.
    pub fn is_valid(&self) -> bool {
        self.battery_percent.is_none_or(|percent| percent <= 100)
            && !(self.source == Source::Unsupported && self.battery_percent.is_some())
    }

    /// On battery, Low Power Mode on, or thermal pressure serious or worse:
    /// the three conditions under which learned growth is held (§11.6).
    pub fn holds(&self) -> (bool, bool, bool) {
        (
            self.source == Source::Battery,
            self.low_power_mode == LowPowerMode::On,
            matches!(self.thermal, Thermal::Serious | Thermal::Critical),
        )
    }
}

/// The native power state of this host. Finite; no subprocess.
pub fn read() -> PowerReading {
    #[cfg(target_os = "macos")]
    {
        macos::read()
    }
    #[cfg(not(target_os = "macos"))]
    {
        PowerReading::UNSUPPORTED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_native_reader_returns_a_valid_state_on_this_host() {
        let reading = read();
        assert!(reading.is_valid(), "{reading:?}");
        // A level is reported only with a known source, never as a stand-in
        // for "no battery".
        if reading.source == Source::Unsupported {
            assert_eq!(reading.battery_percent, None, "{reading:?}");
        }
        #[cfg(target_os = "macos")]
        {
            // macOS always names the providing source (AC, battery or UPS)
            // and a thermal state (nominal when the hardware has none).
            assert_ne!(reading.source, Source::Unsupported, "{reading:?}");
            assert_ne!(reading.thermal, Thermal::Unsupported, "{reading:?}");
            // NFR-028 item 2: Low Power Mode is read through the documented
            // `NSProcessInfo.isLowPowerModeEnabled` (macOS 12+); only its
            // presence is asserted, never whether it is on or off.
            assert_ne!(
                reading.low_power_mode,
                LowPowerMode::Unsupported,
                "{reading:?}"
            );
        }
        // Two passes agree on the hardware shape: a battery does not appear
        // or vanish between back-to-back reads.
        assert_eq!(
            read().battery_percent.is_some(),
            reading.battery_percent.is_some()
        );
    }

    #[test]
    fn unsupported_is_never_zero_and_holds_follow_the_reading() {
        assert!(PowerReading::UNSUPPORTED.is_valid());
        assert_eq!(PowerReading::UNSUPPORTED.holds(), (false, false, false));
        let zero = PowerReading {
            battery_percent: Some(0),
            ..PowerReading::UNSUPPORTED
        };
        assert!(!zero.is_valid());
        let over = PowerReading {
            source: Source::Battery,
            battery_percent: Some(101),
            ..PowerReading::UNSUPPORTED
        };
        assert!(!over.is_valid());
        let held = PowerReading {
            source: Source::Battery,
            battery_percent: Some(40),
            low_power_mode: LowPowerMode::On,
            thermal: Thermal::Critical,
        };
        assert!(held.is_valid());
        assert_eq!(held.holds(), (true, true, true));
        let moderate = PowerReading {
            source: Source::Ac,
            battery_percent: Some(100),
            low_power_mode: LowPowerMode::Off,
            thermal: Thermal::Moderate,
        };
        assert_eq!(moderate.holds(), (false, false, false));
    }
}
