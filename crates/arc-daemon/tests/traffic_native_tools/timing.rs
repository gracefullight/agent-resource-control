//! Intervals share one monotonic origin per test process so overlaps are visible.
use std::{io::Write, sync::OnceLock, time::Instant};

fn origin() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

fn interval(case: &str, phase: &str, start: Instant, end: Instant) {
    let origin = origin();
    // Write through the handle so successful tests also leave runner evidence.
    let record = format!(
        "native-fixture pid={} case={case} phase={phase} start_ms={} end_ms={}\n",
        std::process::id(),
        start.duration_since(origin).as_millis(),
        end.duration_since(origin).as_millis()
    );
    std::io::stderr()
        .lock()
        .write_all(record.as_bytes())
        .expect("write native fixture timing");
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
pub fn family<P>(case: &str, prepare: impl FnOnce() -> P, run: impl FnOnce(P)) {
    let prepared = measure(case, "preparation", prepare);
    let waiting = Instant::now();
    let (_guard, thread, process) = crate::serialization::serial_measured();
    interval(case, "thread-lock", waiting, thread);
    interval(case, "file-lock", thread, process);
    measure(case, "scenario", || run(prepared));
}
