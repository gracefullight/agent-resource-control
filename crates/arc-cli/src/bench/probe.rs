//! The proxy interactive probe (`interactive.response.latency_ms`, MET-029).
//!
//! A foreground loop on its own thread of `arcctl`: after each completion it
//! requests a wake one fixed interval later, performs a fixed small unit of
//! work when woken, and records the delay from the requested wake to the
//! actual completion, in milliseconds on the monotonic clock. It takes
//! exactly the configured number of samples per arm. The two wall-clock
//! times are derived from one origin and recorded as observed.
use super::tuning::Tuning;
use arc_ipc::meter::responsiveness::LatencySample;
use std::{
    hint::black_box,
    thread::{self, JoinHandle},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// Iterations of the fixed unit of work done on each wake.
const UNIT_ITERATIONS: u32 = 10_000;

/// Start the probe; join the handle for its samples.
pub(super) fn start(tuning: Tuning) -> std::io::Result<JoinHandle<Vec<LatencySample>>> {
    thread::Builder::new()
        .name("arcctl-bench-probe".into())
        .spawn(move || run(tuning))
}

fn run(tuning: Tuning) -> Vec<LatencySample> {
    let origin = Instant::now();
    let origin_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default();
    let wall = |at: Instant| origin_ms + at.saturating_duration_since(origin).as_millis() as u64;
    let mut samples = Vec::with_capacity(tuning.samples as usize);
    let mut previous = origin;
    for index in 0..tuning.samples {
        let requested = previous + tuning.interval;
        let now = Instant::now();
        if requested > now {
            thread::sleep(requested - now);
        }
        black_box(unit_of_work());
        let completed = Instant::now();
        samples.push(LatencySample {
            index,
            requested_at_ms: wall(requested),
            completed_at_ms: wall(completed),
            latency_ms: completed.saturating_duration_since(requested).as_secs_f64() * 1000.0,
        });
        previous = completed;
    }
    samples
}

/// A fixed amount of integer work (xorshift), independent of input.
fn unit_of_work() -> u64 {
    let mut state = black_box(0x9E37_79B9_7F4A_7C15_u64);
    for _ in 0..UNIT_ITERATIONS {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_probe_takes_exactly_the_configured_samples_in_order() {
        let tuning = Tuning {
            interval: Duration::from_millis(1),
            samples: 7,
        };
        let samples = start(tuning).unwrap().join().unwrap();
        assert_eq!(samples.len(), 7);
        for (i, sample) in samples.iter().enumerate() {
            assert_eq!(sample.index, i as u32);
            assert!(sample.is_valid(), "{sample:?}");
            assert!(sample.completed_at_ms >= sample.requested_at_ms);
        }
    }
}
