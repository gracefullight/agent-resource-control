//! Phase 5 Lane C: the daemon side of `power.state` (NFR-028) and
//! `daemon.capabilities` (ADR-012).
//!
//! [`state`] answers from the Meter's latest power sample, taken by the
//! sampler on its existing cadence (`arc_meter::power`; the daemon's host
//! source reads `arc_platform::power`): no native work on the request path.
//! Before the first sample, without a Meter, or without a wall-clock time
//! the reply is `METER_UNAVAILABLE`, never a guessed state.
//!
//! [`capabilities`] advertises this platform's resource controls
//! (`arc_ipc::resource_control`). ARC enforces no OS hard limit on any
//! platform yet, so a hard RAM or hard process-group limit is never
//! advertised (SRS §6 L584-L585, §18.2). Process-group control is the
//! identity re-check plus an OS signal (`partial` on Unix, SRS L584), and
//! admission/priority control is the daemon's own (`supported`, SRS L2470).
use arc_ipc::{
    meter::ERROR_METER_UNAVAILABLE,
    power::{self as wire, PowerState},
    resource_control::{CapabilityState, DaemonCapabilities, Platform, ResourceControl},
    Response,
};
use arc_platform::power::{LowPowerMode, PowerReading, Source, Thermal};

/// `power.state`: the latest power sample.
pub(crate) fn state(request_id: &str, meter: Option<&arc_meter::SnapshotReader>) -> Response {
    let state = meter
        .and_then(arc_meter::SnapshotReader::power)
        .and_then(|sample| Some(to_wire(&sample.reading, sample.sampled_at_ms?)))
        .filter(PowerState::is_valid);
    match state.and_then(|state| serde_json::to_value(state).ok()) {
        Some(value) => Response::ok(request_id, value),
        None => Response::error(request_id, ERROR_METER_UNAVAILABLE),
    }
}

/// One native reading on the wire.
pub(crate) fn to_wire(reading: &PowerReading, sampled_at_ms: u64) -> PowerState {
    PowerState {
        schema_version: wire::SCHEMA_VERSION,
        source: match reading.source {
            Source::Ac => wire::PowerSource::Ac,
            Source::Battery => wire::PowerSource::Battery,
            Source::Unsupported => wire::PowerSource::Unsupported,
        },
        battery_percent: reading.battery_percent,
        low_power_mode: match reading.low_power_mode {
            LowPowerMode::On => wire::LowPowerMode::On,
            LowPowerMode::Off => wire::LowPowerMode::Off,
            LowPowerMode::Unsupported => wire::LowPowerMode::Unsupported,
        },
        thermal_pressure: match reading.thermal {
            Thermal::Nominal => wire::ThermalPressure::Nominal,
            Thermal::Moderate => wire::ThermalPressure::Moderate,
            Thermal::Serious => wire::ThermalPressure::Serious,
            Thermal::Critical => wire::ThermalPressure::Critical,
            Thermal::Unsupported => wire::ThermalPressure::Unsupported,
        },
        sampled_at_ms,
    }
}

/// The resource controls of `platform`.
pub(crate) fn resource_control(platform: Platform) -> DaemonCapabilities {
    use CapabilityState::{Partial, Supported, Unsupported};
    let process_group_control = match platform {
        Platform::Macos | Platform::Linux => Partial,
        Platform::Windows | Platform::Other => Unsupported,
    };
    DaemonCapabilities {
        schema_version: arc_ipc::resource_control::SCHEMA_VERSION,
        platform,
        resource_control: ResourceControl {
            hard_ram_limit: Unsupported,
            hard_process_group_limit: Unsupported,
            process_group_control,
            admission_priority_control: Supported,
        },
    }
}

/// `daemon.capabilities`: this platform's resource controls.
pub(crate) fn capabilities(request_id: &str) -> Response {
    let reply = resource_control(Platform::current());
    match serde_json::to_value(&reply) {
        Ok(value) if reply.is_valid() => Response::ok(request_id, value),
        _ => Response::error(request_id, arc_ipc::ERROR_INVALID_REQUEST),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::{power::PowerReason, resource_control::decode_result};

    #[test]
    fn no_platform_advertises_a_hard_limit_and_macos_is_partial_and_supported() {
        for platform in [
            Platform::Macos,
            Platform::Linux,
            Platform::Windows,
            Platform::Other,
        ] {
            let reply = resource_control(platform);
            let decoded = decode_result(&serde_json::to_value(&reply).unwrap()).unwrap();
            assert_eq!(decoded, reply);
            assert_eq!(
                reply.resource_control.hard_ram_limit,
                CapabilityState::Unsupported
            );
            assert_eq!(
                reply.resource_control.hard_process_group_limit,
                CapabilityState::Unsupported
            );
        }
        let macos = resource_control(Platform::Macos).resource_control;
        assert_eq!(macos.process_group_control, CapabilityState::Partial);
        assert_eq!(macos.admission_priority_control, CapabilityState::Supported);
        let reply = capabilities("cap");
        assert_eq!(
            decode_result(&reply.result.unwrap()).unwrap(),
            resource_control(Platform::current())
        );
    }

    /// The meter's learning holds and the wire's `PowerState::reasons`
    /// (the one mapping) agree for every reading.
    #[test]
    fn the_learning_holds_match_the_wire_reasons_for_every_reading() {
        use arc_policy::learning::power::PowerHold;
        for source in [Source::Ac, Source::Battery, Source::Unsupported] {
            for low_power_mode in [
                LowPowerMode::On,
                LowPowerMode::Off,
                LowPowerMode::Unsupported,
            ] {
                for thermal in [
                    Thermal::Nominal,
                    Thermal::Moderate,
                    Thermal::Serious,
                    Thermal::Critical,
                    Thermal::Unsupported,
                ] {
                    let reading = PowerReading {
                        source,
                        battery_percent: None,
                        low_power_mode,
                        thermal,
                    };
                    let wire = to_wire(&reading, 5);
                    assert!(wire.is_valid());
                    let holds = arc_meter::power::holds(&reading);
                    let held: Vec<&str> = PowerHold::ALL
                        .into_iter()
                        .filter(|hold| holds.contains(*hold))
                        .map(PowerHold::as_str)
                        .collect();
                    let reasons: Vec<&str> = wire
                        .reasons()
                        .into_iter()
                        .map(PowerReason::as_str)
                        .collect();
                    assert_eq!(held, reasons, "{reading:?}");
                }
            }
        }
    }

    #[test]
    fn without_a_sample_the_state_is_unavailable_never_guessed() {
        let reply = state("power", None);
        assert_eq!(reply.error.unwrap().code, ERROR_METER_UNAVAILABLE);
    }
}
