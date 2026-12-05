//! The OFF boundary of an in-flight delivery, and the delivery counters.
//!
//! A delivery reads its batch while `telemetry.enabled` is ON and posts it
//! later, so OFF can commit in between. Every committed OFF bumps a
//! generation ([`switched_off`], called right after the switch transaction
//! commits and before its reply); a delivery opens a [`Stage`] before it
//! reads the batch. Every socket write of the post runs inside
//! [`Stage::while_live`], which holds the read side of a gate whose write
//! side the OFF takes while it bumps the generation: once `switched_off`
//! returns, no write is in progress and none can start. The OFF also wakes
//! [`Stage::cancelled`], so a post waiting anywhere (connect, handshake, a
//! write or flush the peer has not taken, the reply) is dropped at once. A
//! send staged before an OFF therefore writes nothing more, even if
//! telemetry is turned ON again meanwhile.
//!
//! The counters make the negative provable: a test waits until an attempt
//! finished or was cancelled before it asserts that nothing was received.
//! They are reported only when `ARC_TELEMETRY_DIAGNOSTICS` is set (a test
//! seam), so the production status wire shape is unchanged.
use arc_ipc::sweep::telemetry::DeliveryDiagnostics;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    PoisonError, RwLock,
};
use tokio::sync::Notify;

pub(crate) const DIAGNOSTICS_ENV: &str = "ARC_TELEMETRY_DIAGNOSTICS";

/// Bumped by every committed `telemetry.enabled` OFF.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static ATTEMPTS: AtomicU64 = AtomicU64::new(0);
static CONNECTS: AtomicU64 = AtomicU64::new(0);
static SENT_EVENTS: AtomicU64 = AtomicU64::new(0);
static CANCELLED: AtomicU64 = AtomicU64::new(0);

/// Excludes a socket write (read side) from an OFF (write side).
static GATE: RwLock<()> = RwLock::new(());
/// Wakes every post waiting in [`Stage::cancelled`].
static OFF: Notify = Notify::const_new();

/// A committed OFF: every send staged before now must not be written. On
/// return no staged write is in progress and none can start.
pub(crate) fn switched_off() {
    {
        let _gate = GATE.write().unwrap_or_else(PoisonError::into_inner);
        GENERATION.fetch_add(1, Ordering::AcqRel);
    }
    OFF.notify_waiters();
}

/// The send a delivery staged: valid until the next committed OFF.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stage(u64);
impl Stage {
    /// Open before the batch is read, so an OFF after the read is seen.
    pub(super) fn open() -> Self {
        Self(GENERATION.load(Ordering::Acquire))
    }
    pub(super) fn live(self) -> bool {
        GENERATION.load(Ordering::Acquire) == self.0
    }
    /// Run `write` only while this stage is live, never concurrently with
    /// an OFF; `None` when an OFF committed.
    pub(super) fn while_live<T>(self, write: impl FnOnce() -> T) -> Option<T> {
        let _gate = GATE.read().unwrap_or_else(PoisonError::into_inner);
        self.live().then(write)
    }
    /// Resolves once an OFF committed after this stage was opened.
    pub(super) async fn cancelled(self) {
        loop {
            let notified = OFF.notified();
            let mut notified = std::pin::pin!(notified);
            notified.as_mut().enable();
            if !self.live() {
                return;
            }
            notified.await;
        }
    }
}

/// Serialises the unit tests that commit an OFF on the shared generation.
#[cfg(test)]
pub(super) static OFF_TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) fn connect_started() {
    CONNECTS.fetch_add(1, Ordering::AcqRel);
}
pub(super) fn sent(events: u64) {
    SENT_EVENTS.fetch_add(events, Ordering::AcqRel);
}
pub(super) fn cancelled() {
    CANCELLED.fetch_add(1, Ordering::AcqRel);
}
pub(super) fn attempt_finished() {
    ATTEMPTS.fetch_add(1, Ordering::AcqRel);
}

#[cfg(test)]
pub(crate) fn connects_started() -> u64 {
    CONNECTS.load(Ordering::Acquire)
}

/// The counters, only while the diagnostics seam is set.
pub(super) fn diagnostics() -> Option<DeliveryDiagnostics> {
    std::env::var_os(DIAGNOSTICS_ENV)
        .filter(|value| !value.is_empty())
        .map(|_| DeliveryDiagnostics {
            attempts: ATTEMPTS.load(Ordering::Acquire),
            connects: CONNECTS.load(Ordering::Acquire),
            sent_events: SENT_EVENTS.load(Ordering::Acquire),
            cancelled: CANCELLED.load(Ordering::Acquire),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stage_opened_before_an_off_is_never_live_again() {
        let _off = OFF_TESTS.blocking_lock();
        let before = Stage::open();
        assert!(before.live());
        switched_off();
        assert!(!before.live(), "OFF cancels a staged send");
        let after = Stage::open();
        assert!(after.live(), "a stage opened after the OFF is valid");
        assert!(!before.live(), "turning ON again does not revive it");
        assert_eq!(before.while_live(|| ()), None, "no write after the OFF");
        assert_eq!(after.while_live(|| 7), Some(7));
    }
}
