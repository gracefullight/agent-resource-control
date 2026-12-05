//! Phase 4 traffic-polish admission hooks (contract, wave 1;
//! `.arc-verify/phase-4-traffic-polish/contract.md`). Integration owns this
//! file; each hook only delegates to its lane module.
//!
//! - [`record`] (enqueue transaction, after the queue entry is written):
//!   Lane A `coalesce::record` stores the fingerprint, Lane B
//!   `resource_hold::record` stores the claims.
//! - [`queued`] (every admission attempt of a QUEUED job, before the memory
//!   hold): Lane A `coalesce::queued` may answer `Superseded` (cancel before
//!   start) or `Joined` (no permit, no start).
//! - [`hold`] (after the memory hold, before any grant): Lane B
//!   `resource_hold::check` may answer `Queued` for `disk_io_pressure` or
//!   `resource_conflict`.
//!
//! A hook answers `None` to leave admission unchanged. No hook signals a
//! running job, takes a second permit or starts a second process; a job
//! without a fingerprint or claims, or with unknown inputs, is unaffected.
use super::{coalesce, resource_hold, store::Entry};
use crate::jobs::JobResult;
use arc_ipc::{
    jobs::JobSnapshot,
    traffic::{scheduling::SchedulingFields, JobResult as Reply},
};
pub use arc_policy::traffic_gate::DiskIoLevel;
use arc_policy::EffectivePolicy;
use rusqlite::Connection;
use std::cell::Cell;

/// The daemon's inputs to the hold check, installed for one writer call by
/// [`hold_scope`]. The default (`DiskIoLevel::Unknown`) never holds a job.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HoldInputs {
    pub disk_io: DiskIoLevel,
}

thread_local! {
    static INPUTS: Cell<HoldInputs> = const { Cell::new(HoldInputs { disk_io: DiskIoLevel::Unknown }) };
}

/// Restores the previous inputs of this thread on drop.
pub struct HoldScope(HoldInputs);

/// Install `inputs` for the admission calls this thread makes until the
/// returned scope drops (the daemon's `db_worker::traffic` writer call).
pub fn hold_scope(inputs: HoldInputs) -> HoldScope {
    HoldScope(INPUTS.with(|cell| cell.replace(inputs)))
}

impl Drop for HoldScope {
    fn drop(&mut self) {
        INPUTS.with(|cell| cell.set(self.0));
    }
}

/// The inputs installed on this thread, else the default.
pub fn hold_inputs() -> HoldInputs {
    INPUTS.with(Cell::get)
}

/// Enqueue hook: record a new job's admission facts in its transaction.
pub(super) fn record(
    tx: &Connection,
    job: &JobSnapshot,
    scheduling: Option<&SchedulingFields>,
    now: u64,
) -> JobResult<()> {
    let Some(fields) = scheduling else {
        return Ok(());
    };
    coalesce::record(tx, job, fields.fingerprint.as_deref(), now)?;
    resource_hold::record(tx, job, &fields.claims, now)
}

/// Queued hook (Lane A): supersession or coalescing of a QUEUED job.
pub(super) fn queued(
    connection: &Connection,
    job: &JobSnapshot,
    entry: &Entry,
    effective: &EffectivePolicy,
    now: u64,
) -> JobResult<Option<Reply>> {
    coalesce::queued(connection, job, entry, effective, now)
}

/// Hold hook (Lane B): disk I/O pressure and exclusive-resource conflicts.
pub(super) fn hold(
    connection: &Connection,
    job: &JobSnapshot,
    entry: &Entry,
    effective: &EffectivePolicy,
    now: u64,
) -> JobResult<Option<Reply>> {
    resource_hold::check(connection, job, entry, effective, hold_inputs(), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_scope_installs_and_restores_this_threads_inputs() {
        assert_eq!(hold_inputs(), HoldInputs::default());
        {
            let _outer = hold_scope(HoldInputs {
                disk_io: DiskIoLevel::High,
            });
            assert_eq!(hold_inputs().disk_io, DiskIoLevel::High);
            {
                let _inner = hold_scope(HoldInputs {
                    disk_io: DiskIoLevel::Normal,
                });
                assert_eq!(hold_inputs().disk_io, DiskIoLevel::Normal);
            }
            assert_eq!(hold_inputs().disk_io, DiskIoLevel::High);
        }
        assert_eq!(hold_inputs(), HoldInputs::default());
    }
}
