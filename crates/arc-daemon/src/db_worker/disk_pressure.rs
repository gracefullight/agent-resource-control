//! TRF-012 disk I/O pressure classifier (Phase 4 traffic-polish Lane B).
//! `db_worker::traffic::execute_observed` installs [`inputs`] for each
//! writer call through `arc_storage::jobs::traffic::hold_scope`.
//!
//! The level is the latest fresh rate of `NativeSample::disk_io` (read +
//! written bytes per second between two samples of the daemon's one
//! sampler, `arc_meter::disk_io::latest`) against the internal
//! `PolicyTuning::{disk_io_high_bytes_per_sec, disk_io_normal_bytes_per_sec}`
//! (DEC-020: only the explicit daemon tuning file overrides them) with
//! hysteresis: at or above `high` is High; below `normal` is Normal; in
//! between the previous level holds, so a rate hovering at one threshold
//! never flaps. No reading, a first sample, a counter reset, a stale reading
//! or an unreadable tuning is `Unknown`, which never holds a job. The level
//! only gates new admissions; nothing here touches a running job.
use arc_storage::jobs::traffic::{DiskIoLevel, HoldInputs};
use std::sync::Mutex;

/// The last classified level; the hysteresis state of the band.
static LEVEL: Mutex<DiskIoLevel> = Mutex::new(DiskIoLevel::Unknown);

pub(crate) fn inputs() -> HoldInputs {
    let thresholds = super::learning_tuning::current()
        .ok()
        .map(|tuning| Thresholds {
            high: tuning.disk_io_high_bytes_per_sec,
            normal: tuning.disk_io_normal_bytes_per_sec,
        });
    let rate = arc_meter::disk_io::latest().map(|rate| rate.bytes_per_sec);
    let mut level = LEVEL.lock().unwrap_or_else(|e| e.into_inner());
    *level = classify(*level, rate, thresholds);
    HoldInputs { disk_io: *level }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Thresholds {
    high: u64,
    normal: u64,
}

/// One classification; idempotent for an unchanged rate, so evaluating it
/// on every writer call equals evaluating it once per sample.
fn classify(
    previous: DiskIoLevel,
    rate: Option<u64>,
    thresholds: Option<Thresholds>,
) -> DiskIoLevel {
    let (Some(rate), Some(Thresholds { high, normal })) = (rate, thresholds) else {
        return DiskIoLevel::Unknown;
    };
    if normal > high {
        DiskIoLevel::Unknown
    } else if rate >= high {
        DiskIoLevel::High
    } else if rate < normal || previous != DiskIoLevel::High {
        DiskIoLevel::Normal
    } else {
        DiskIoLevel::High
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DiskIoLevel::{High, Normal, Unknown};

    #[test]
    fn rates_classify_with_hysteresis_and_unknown_inputs_never_hold() {
        let t = Some(Thresholds {
            high: 512,
            normal: 256,
        });
        assert_eq!(classify(Unknown, None, t), Unknown);
        assert_eq!(classify(High, None, t), Unknown);
        assert_eq!(classify(Normal, Some(10_000), None), Unknown);
        assert_eq!(classify(Unknown, Some(0), t), Normal);
        assert_eq!(classify(Unknown, Some(512), t), High);
        assert_eq!(classify(Normal, Some(511), t), Normal);
        assert_eq!(classify(Unknown, Some(300), t), Normal);
        // Inside the band a High level stays High until the rate drops
        // below `normal`; re-evaluating an unchanged rate changes nothing.
        assert_eq!(classify(High, Some(300), t), High);
        assert_eq!(classify(High, Some(256), t), High);
        assert_eq!(classify(High, Some(255), t), Normal);
        let mut level = Unknown;
        for rate in [600, 300, 300, 100, 300] {
            level = classify(level, Some(rate), t);
            assert_eq!(classify(level, Some(rate), t), level);
        }
        assert_eq!(level, Normal);
        let inverted = Some(Thresholds { high: 1, normal: 2 });
        assert_eq!(classify(High, Some(5), inverted), Unknown);
    }
}
