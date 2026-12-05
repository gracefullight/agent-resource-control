//! The host disk I/O rate between two samples of one sampler (TRF-012;
//! Phase 4 traffic-polish Lane B). [`crate::Sampler`] feeds every native
//! sample's `NativeSample::disk_io` counters to its [`Tracker`] and
//! publishes the rate, with that sample's staleness bound, to
//! [`latest`]. The daemon's disk I/O pressure classifier reads [`latest`]
//! at admission; nothing here classifies, schedules or persists.
//!
//! No reading, a first sample, a counter that moved back (a reset or a
//! detached driver) and a stale publication all read as `None`, which the
//! classifier treats as unknown: an unverifiable reading never holds a job.
//! The rate is not part of `MeterSnapshot`, so no IPC, schema or desktop
//! reader changes. A daemon runs exactly one sampler; the last publication
//! of the process is the current one.
use arc_core::meter::Reading;
use arc_platform::DiskIoCounters;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// Read plus written bytes and operations per second between two samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskIoRate {
    pub bytes_per_sec: u64,
    pub operations_per_sec: u64,
}

/// The previous counters of one sampler.
#[derive(Debug, Default)]
pub(crate) struct Tracker {
    previous: Option<(u64, DiskIoCounters)>,
}

impl Tracker {
    /// The rate since this sampler's previous available counters, if any.
    pub(crate) fn observe(
        &mut self,
        reading: &Reading<DiskIoCounters>,
        monotonic_ms: u64,
    ) -> Option<DiskIoRate> {
        let Reading::Available { value } = reading else {
            self.previous = None;
            return None;
        };
        let (then, old) = self.previous.replace((monotonic_ms, *value))?;
        let elapsed = monotonic_ms.checked_sub(then).filter(|ms| *ms > 0)?;
        let delta = |new: u64, old: u64| new.checked_sub(old);
        let bytes = delta(value.bytes_read, old.bytes_read)?
            .checked_add(delta(value.bytes_written, old.bytes_written)?)?;
        let operations = delta(value.operations_read, old.operations_read)?
            .checked_add(delta(value.operations_written, old.operations_written)?)?;
        Some(DiskIoRate {
            bytes_per_sec: per_second(bytes, elapsed),
            operations_per_sec: per_second(operations, elapsed),
        })
    }

    pub(crate) fn reset(&mut self) {
        self.previous = None;
    }
}

fn per_second(delta: u64, elapsed_ms: u64) -> u64 {
    (u128::from(delta) * 1000 / u128::from(elapsed_ms)).min(u128::from(u64::MAX)) as u64
}

/// One latest rate and the instant after which it is stale.
pub(crate) struct Publication(Mutex<Option<(Option<DiskIoRate>, Instant)>>);

impl Publication {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub(crate) fn publish(&self, rate: Option<DiskIoRate>, now: Instant, valid_for: Duration) {
        let fresh_until = now.checked_add(valid_for).unwrap_or(now);
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((rate, fresh_until));
    }

    pub(crate) fn latest(&self, now: Instant) -> Option<DiskIoRate> {
        let guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (rate, fresh_until) = (*guard)?;
        (now <= fresh_until).then_some(rate).flatten()
    }
}

static PUBLICATION: Publication = Publication::new();

/// Called by the sampler after each observation.
pub(crate) fn publish(rate: Option<DiskIoRate>, stale_after_ms: u64) {
    PUBLICATION.publish(rate, Instant::now(), Duration::from_millis(stale_after_ms));
}

/// The latest sample's rate while it is fresh, else `None` (unknown).
pub fn latest() -> Option<DiskIoRate> {
    PUBLICATION.latest(Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters(read: u64, written: u64) -> Reading<DiskIoCounters> {
        Reading::Available {
            value: DiskIoCounters {
                bytes_read: read,
                bytes_written: written,
                operations_read: read / 4096,
                operations_written: written / 4096,
            },
        }
    }

    #[test]
    fn the_rate_needs_two_available_samples_and_a_reset_or_gap_is_unknown() {
        let mut tracker = Tracker::default();
        assert_eq!(tracker.observe(&counters(0, 0), 1000), None);
        assert_eq!(
            tracker.observe(&counters(4096 * 100, 4096 * 300), 3000),
            Some(DiskIoRate {
                bytes_per_sec: 4096 * 200,
                operations_per_sec: 200,
            })
        );
        // A counter that moved back (driver detached, reboot) is unknown once.
        assert_eq!(tracker.observe(&counters(0, 4096 * 300), 4000), None);
        assert_eq!(
            tracker.observe(&counters(4096, 4096 * 300), 5000),
            Some(DiskIoRate {
                bytes_per_sec: 4096,
                operations_per_sec: 1,
            })
        );
        // No reading forgets the baseline; the same instant gives no rate.
        assert_eq!(tracker.observe(&Reading::Unsupported {}, 6000), None);
        assert_eq!(tracker.observe(&counters(8192, 0), 7000), None);
        assert_eq!(tracker.observe(&counters(8192, 0), 7000), None);
        tracker.reset();
        assert_eq!(tracker.observe(&counters(u64::MAX, u64::MAX), 8000), None);
        assert_eq!(
            tracker
                .observe(&counters(u64::MAX, u64::MAX), 9000)
                .map(|r| r.bytes_per_sec),
            Some(0)
        );
    }

    #[test]
    fn a_publication_is_read_only_while_fresh() {
        let publication = Publication::new();
        let now = Instant::now();
        assert_eq!(publication.latest(now), None);
        let rate = DiskIoRate {
            bytes_per_sec: 7,
            operations_per_sec: 1,
        };
        publication.publish(Some(rate), now, Duration::from_millis(3000));
        assert_eq!(
            publication.latest(now + Duration::from_millis(3000)),
            Some(rate)
        );
        assert_eq!(publication.latest(now + Duration::from_millis(3001)), None);
        publication.publish(None, now, Duration::from_millis(3000));
        assert_eq!(publication.latest(now), None);
    }
}
