//! The frozen identity-verified termination interface (owned-resources
//! contract, wave 1). Signature frozen; Lane C owns the internals.
//!
//! [`request`] asks the wrapper that supervises `job_id` to deliver one
//! signal to its own child through the existing wrapper-mediated executor
//! (`executor::request`): the wrapper re-verifies the child's PID, start
//! time, UID and executable under its own wait gate, the request write holds
//! a start permit (SAFE-013) and waits on `Point::ReaperTerm`/`ReaperKill`.
//! This daemon never calls kill. Without an installed Reaper or a registered
//! capability for the job nothing is sent ([`Outcome::Untracked`]).
//!
//! The caller owns the decision: it has already claimed its own ledger row
//! and re-checks the resource after the outcome. A delivered or possibly
//! delivered signal is recorded on the capability exactly as a Reaper pass
//! records it, so the wrapper's later outcome is attributed once. Lane B
//! terminates an orphan browser only through this function.
use super::{evidence, executor, registry::Registry};
use arc_ipc::{jobs::JobId, reaper::Signal};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

/// The result of one request. Only `Signaled` means the wrapper accepted
/// and delivered the signal; nothing else is a termination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Signaled,
    /// The wrapper refused (identity changed, child gone ...); its code.
    Refused(&'static str),
    /// Nothing reached the wrapper; the reason.
    Unreachable(&'static str),
    /// Possibly delivered; no reply confirmed it.
    Unconfirmed,
    /// The committed Governor master switch was OFF; nothing was written.
    GloballyOff,
    /// No Reaper is running or the job has no registered capability.
    Untracked,
}

static REGISTRY: OnceLock<Arc<Registry>> = OnceLock::new();

/// Called once by `reaper::start` with the running Reaper's registry.
pub(super) fn install(registry: &Arc<Registry>) {
    let _ = REGISTRY.set(Arc::clone(registry));
}

/// The installed registry, once `reaper::start` ran.
pub(super) fn registry() -> Option<Arc<Registry>> {
    REGISTRY.get().cloned()
}

/// Ask `job_id`'s wrapper to deliver `signal` to its child within `budget`.
#[allow(dead_code)] // wave 2 (Lane B, Lane C) calls it
pub(crate) async fn request(job_id: &JobId, signal: Signal, budget: Duration) -> Outcome {
    let Some(registry) = REGISTRY.get() else {
        return Outcome::Untracked;
    };
    let Some(capability) = registry.get(job_id) else {
        return Outcome::Untracked;
    };
    let child = evidence::requested(&capability);
    let now_ms = super::fixture::now_ms();
    match executor::request(job_id, &capability, child, signal, budget).await {
        executor::Reply::Signaled => {
            registry.sent(job_id, signal, now_ms, true);
            Outcome::Signaled
        }
        executor::Reply::Unconfirmed => {
            registry.sent(job_id, signal, now_ms, false);
            Outcome::Unconfirmed
        }
        executor::Reply::Refused(reason) => Outcome::Refused(reason.code()),
        executor::Reply::Unreachable(reason) => Outcome::Unreachable(reason),
        executor::Reply::GloballyOff => Outcome::GloballyOff,
    }
}
