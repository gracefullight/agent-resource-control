//! Intervals share one monotonic origin per test process so overlaps are visible.
use std::{io::Write, sync::OnceLock, time::Instant};

fn origin() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

fn interval(case: &str, phase: &str, start: Instant, end: Instant) {
    record(case, phase, start, end, "");
}

/// One diagnostic record per `super::settled` wait, naming the observed
/// signal (`frontier` or `sequence`) that ended it. Not an assertion.
pub(super) fn settled(case: &str, signal: &str, start: Instant) {
    origin();
    record(
        case,
        "settled",
        start,
        Instant::now(),
        &format!(" signal={signal}"),
    );
}

fn record(case: &str, phase: &str, start: Instant, end: Instant, extra: &str) {
    let origin = origin();
    // Write through the handle so successful tests also leave runner evidence.
    let record = format!(
        "native-fixture pid={} case={case} phase={phase} start_ms={} end_ms={}{extra}\n",
        std::process::id(),
        start.saturating_duration_since(origin).as_millis(),
        end.saturating_duration_since(origin).as_millis()
    );
    std::io::stderr()
        .lock()
        .write_all(record.as_bytes())
        .expect("write native fixture timing");
}

/// One record per real seed build or reuse; the runner log counts them per key.
pub(super) fn seed(family: &str, action: &str, key: &str) {
    let record = format!(
        "native-seed family={family} {action} key={key} pid={}\n",
        std::process::id()
    );
    std::io::stderr()
        .lock()
        .write_all(record.as_bytes())
        .expect("write native seed record");
}

pub(super) fn measure<T>(case: &str, phase: &str, run: impl FnOnce() -> T) -> T {
    origin();
    let start = Instant::now();
    let result = run();
    interval(case, phase, start, Instant::now());
    result
}

/// Daemon-independent preparation runs before the daemon fixture lock is
/// requested; only the scenario, which receives the prepared value, holds it.
/// No scenario takes the lock before the process-wide native prewarm barrier
/// (`super::prewarm_all`) has finished every family's off-lock native builds.
pub fn family<P>(case: &str, prepare: impl FnOnce() -> P, run: impl FnOnce(P)) {
    let prepared = measure(case, "preparation", prepare);
    measure(case, "barrier", super::prewarm_all);
    let waiting = Instant::now();
    let (_guard, thread, process) = crate::serialization::serial_measured();
    interval(case, "thread-lock", waiting, thread);
    interval(case, "file-lock", thread, process);
    measure(case, "scenario", || run(prepared));
}
