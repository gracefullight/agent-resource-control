//! Explicit injected source; all startup, routing and supervision is production code.
//! `ARC_PRESSURE_CONTROL` injects the memory pressure; the optional
//! `ARC_SWAP_CONTROL` (Phase 4) injects `swap_used_bytes` as decimal bytes.
//! `ARC_DISK_IO_CONTROL` (Phase 4 traffic polish, TRF-012) injects the host
//! disk I/O rate as decimal bytes per second: the fixture advances
//! cumulative `disk_io` counters by that rate over each sample interval, so
//! the production sampler and classifier measure it. Unset, `disk_io` is
//! `Unsupported` (never a hold), so no target depends on host disk activity.
//! `ARC_POWER_CONTROL` (Phase 5 Lane C, NFR-028) injects the power sample:
//! `<ac|battery|unsupported> <percent|-> <on|off|unsupported>
//! <nominal|moderate|serious|critical|unsupported>`, for example
//! `battery 40 off nominal`. Unset or unreadable, the power sample is
//! unsupported (never a hold), so no target depends on the host's power.
#![allow(dead_code)]
#[path = "../../src/accept_recovery.rs"]
mod accept_recovery;
#[path = "../../src/admission.rs"]
mod admission;
#[path = "../../src/connection.rs"]
mod connection;
#[path = "../../src/db_worker.rs"]
mod db_worker;
#[path = "../../src/entry.rs"]
mod entry;
#[path = "../../src/instance.rs"]
mod instance;
#[path = "../../src/job_meter_dispatch.rs"]
mod job_meter_dispatch;
#[path = "../../src/lifecycle.rs"]
mod lifecycle;
#[path = "../../src/limits.rs"]
mod limits;
#[path = "../../src/meter.rs"]
mod meter;
#[cfg(test)]
#[path = "../support/native_fixture.rs"]
mod native_fixture;
#[path = "../../src/platform.rs"]
mod platform;
#[path = "../../src/reaper.rs"]
mod reaper;
#[path = "../../src/runtime_metrics.rs"]
mod runtime_metrics;
#[path = "../../src/runtime_report.rs"]
mod runtime_report;
#[path = "../../src/server.rs"]
mod server;
#[path = "../../src/sweep/mod.rs"]
mod sweep;
#[path = "../../src/switch_effects/mod.rs"]
mod switch_effects;
#[path = "../../src/transport.rs"]
mod transport;
#[cfg(test)]
#[path = "../../src/transport_test_support.rs"]
mod transport_test_support;
use arc_core::{
    meter::{Diagnostic, MemoryPressure, Reading},
    process_identity::ProcessIdentity,
};
use arc_meter::{MeterWorker, NativeSource, SamplingPolicy, SystemSource};
use arc_platform::{
    power::{LowPowerMode, PowerReading, Source, Thermal},
    DiskIoCounters,
};
use std::{io::Read, path::PathBuf, sync::OnceLock, time::Instant};

static CLOCK_PATH: OnceLock<PathBuf> = OnceLock::new();
fn fixture_now() -> u64 {
    std::fs::read_to_string(CLOCK_PATH.get().expect("fixture clock initialized"))
        .expect("fixture clock readable")
        .parse()
        .expect("fixture clock is milliseconds")
}

struct Controlled {
    system: SystemSource,
    control: PathBuf,
    /// Phase 4 (contract, wave 1): the optional `ARC_SWAP_CONTROL` file.
    swap: Option<PathBuf>,
    /// Phase 4 traffic polish: the optional `ARC_DISK_IO_CONTROL` file and
    /// the injected cumulative counters at the previous sample.
    disk: Option<(PathBuf, DiskIoCounters, Option<u64>)>,
    /// Phase 5 Lane C: the optional `ARC_POWER_CONTROL` file.
    power: Option<PathBuf>,
}

/// The injected power sample of `ARC_POWER_CONTROL` (see the module docs).
fn power_sample(path: &std::path::Path) -> Option<PowerReading> {
    let mut bytes = Vec::with_capacity(64);
    std::fs::File::open(path)
        .and_then(|file| file.take(64).read_to_end(&mut bytes))
        .ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    let words: Vec<&str> = text.split_whitespace().collect();
    let [source, percent, low_power, thermal] = words.as_slice() else {
        return None;
    };
    let reading = PowerReading {
        source: match *source {
            "ac" => Source::Ac,
            "battery" => Source::Battery,
            "unsupported" => Source::Unsupported,
            _ => return None,
        },
        battery_percent: match *percent {
            "-" => None,
            value => Some(value.parse().ok()?),
        },
        low_power_mode: match *low_power {
            "on" => LowPowerMode::On,
            "off" => LowPowerMode::Off,
            "unsupported" => LowPowerMode::Unsupported,
            _ => return None,
        },
        thermal: match *thermal {
            "nominal" => Thermal::Nominal,
            "moderate" => Thermal::Moderate,
            "serious" => Thermal::Serious,
            "critical" => Thermal::Critical,
            "unsupported" => Thermal::Unsupported,
            _ => return None,
        },
    };
    reading.is_valid().then_some(reading)
}

/// A decimal file of at most 24 bytes, else `None`.
fn decimal(path: &std::path::Path) -> Option<u64> {
    let mut bytes = Vec::with_capacity(24);
    std::fs::File::open(path)
        .and_then(|file| file.take(24).read_to_end(&mut bytes))
        .ok()
        .and_then(|_| std::str::from_utf8(&bytes).ok())
        .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|text| text.parse::<u64>().ok())
}
impl NativeSource for Controlled {
    fn sample(&mut self) -> arc_platform::NativeSample {
        let mut sample = self.system.sample();
        // No native sample is called Critical by this fixture: this field is
        // explicitly injected. Other fields still come from SystemSource.
        let mut bytes = Vec::with_capacity(32);
        let control = std::fs::File::open(&self.control)
            .and_then(|file| file.take(32).read_to_end(&mut bytes))
            .map(|_| bytes);
        sample.memory_pressure = match control.as_deref() {
            Ok(b"Normal") => Reading::Available {
                value: MemoryPressure::Normal,
            },
            Ok(b"Critical") => Reading::Available {
                value: MemoryPressure::Critical,
            },
            Ok(b"Warning") => Reading::Available {
                value: MemoryPressure::Warning,
            },
            Ok(b"Unsupported") => Reading::Unsupported {},
            Ok(b"Denied") => Reading::Denied {},
            _ => Reading::Failed {
                diagnostic: Diagnostic::bounded("injected_source_unavailable"),
            },
        };
        // With ARC_SWAP_CONTROL set, swap_used_bytes is explicitly injected
        // too: the file holds decimal bytes; anything else reads as Failed.
        // Unset, swap still comes from SystemSource as before.
        if let Some(path) = &self.swap {
            sample.swap_used_bytes = match decimal(path) {
                Some(value) => Reading::Available { value },
                None => Reading::Failed {
                    diagnostic: Diagnostic::bounded("injected_source_unavailable"),
                },
            };
        }
        // TRF-012: the injected rate advances the written-bytes counter over
        // this sample's interval; an unreadable file reads as Failed.
        sample.disk_io = match &mut self.disk {
            None => Reading::Unsupported {},
            Some((path, total, last)) => match decimal(path) {
                Some(rate) => {
                    let elapsed = last.map_or(0, |last| sample.monotonic_ms.saturating_sub(last));
                    let bytes = (u128::from(rate) * u128::from(elapsed) / 1000) as u64;
                    total.bytes_written = total.bytes_written.saturating_add(bytes);
                    total.operations_written =
                        total.operations_written.saturating_add(bytes / 4096);
                    *last = Some(sample.monotonic_ms);
                    Reading::Available { value: *total }
                }
                None => Reading::Failed {
                    diagnostic: Diagnostic::bounded("injected_source_unavailable"),
                },
            },
        };
        sample
    }
    /// Only this field is injected; the production worker samples it on its
    /// cadence and publishes it to the learning hooks.
    fn power(&mut self) -> PowerReading {
        self.power
            .as_deref()
            .and_then(power_sample)
            .unwrap_or(PowerReading::UNSUPPORTED)
    }
}
#[tokio::main(worker_threads = 2)]
async fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--fixture-daemon-clock")) {
        let path = args.next().expect("explicit fixture clock path");
        assert!(args.next().is_none());
        CLOCK_PATH
            .set(PathBuf::from(path))
            .expect("one fixture clock");
        db_worker::jobs::install_fixture_time_source(fixture_now);
    }
    let control =
        PathBuf::from(std::env::var_os("ARC_PRESSURE_CONTROL").expect("explicit control file"));
    let epoch = Instant::now();
    let meter = MeterWorker::start(
        Controlled {
            system: SystemSource::new(epoch),
            control,
            swap: std::env::var_os("ARC_SWAP_CONTROL").map(PathBuf::from),
            disk: std::env::var_os("ARC_DISK_IO_CONTROL").map(|path| {
                let zero = DiskIoCounters {
                    bytes_read: 0,
                    bytes_written: 0,
                    operations_read: 0,
                    operations_written: 0,
                };
                (PathBuf::from(path), zero, None)
            }),
            power: std::env::var_os("ARC_POWER_CONTROL").map(PathBuf::from),
        },
        ProcessIdentity::capture(std::process::id()).unwrap(),
        epoch,
        SamplingPolicy::new(10_000, 1000, 1000).unwrap(),
    )
    .unwrap();
    // The worker's active cadence bounds synchronization during acceptance.
    meter.activity().set_active(true);
    entry::run(Some(meter)).await
}
