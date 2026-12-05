//! Seams for an explicitly selected fixture daemon. The resident daemon never
//! installs them: its clock is the sweep cadence's clock (the system clock,
//! shifted only by `ARC_SWEEP_CLOCK_SHIFT_FILE` when that seam is set), its
//! passes follow the policy interval or the sweep kind, and no evidence
//! fault exists.
use std::sync::OnceLock;

pub(crate) struct Seams {
    /// Injected wall clock in milliseconds.
    pub now_ms: fn() -> u64,
    /// The sequence number of a requested pass, if any.
    pub requested: fn() -> Option<u64>,
    /// Called after the pass with that sequence number has finished.
    pub completed: fn(u64),
    /// An injected evidence fault by name. Always reported as injected.
    pub fault: fn(&str) -> Option<String>,
    /// Called with `TERM` or `KILL` immediately before a request frame is
    /// written to a wrapper, under the start permit.
    pub emitted: fn(&str),
}

static SEAMS: OnceLock<Seams> = OnceLock::new();

#[allow(dead_code)] // Only the Reaper fixture daemon installs seams.
pub(crate) fn install(seams: Seams) {
    assert!(SEAMS.set(seams).is_ok(), "Reaper seams installed twice");
}

pub(super) fn seams() -> Option<&'static Seams> {
    SEAMS.get()
}

pub(super) fn now_ms() -> u64 {
    match seams() {
        Some(seams) => (seams.now_ms)(),
        // The production clock is the sweep cadence's: the system clock,
        // plus the `ARC_SWEEP_CLOCK_SHIFT_FILE` test seam when it is set.
        None => crate::sweep::cadence_now_ms(),
    }
}

pub(super) fn fault(name: &str) -> Option<String> {
    seams().and_then(|seams| (seams.fault)(name))
}

pub(super) fn emitted(signal: &str) {
    if let Some(seams) = seams() {
        (seams.emitted)(signal);
    }
}
