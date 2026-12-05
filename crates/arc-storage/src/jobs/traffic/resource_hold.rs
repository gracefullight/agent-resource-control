//! TRF-012 disk I/O pressure and TRF-017 exclusive-resource holds (Phase 4
//! traffic-polish Lane B). Called only through `polish.rs`.
//!
//! - [`record`] (enqueue transaction) writes the job's `job_resource_claims`
//!   rows: the SHA-256 of `<kind>:<key>` and the redacted display key. The
//!   key is already credential-free (`ResourceClaim::is_valid` refuses `@`,
//!   and `arc_detector::claims` drops users, passwords, queries and
//!   fragments); nothing else of the command or environment is stored.
//! - [`check`] (each admission attempt of a QUEUED job, after the memory
//!   hold) answers `Reply::Queued` and records the decision
//!   `disk_io_pressure` for a Build or Test job while `inputs.disk_io` is
//!   High, or `resource_conflict` for a job with a claim that a granted or
//!   running job (`RESERVED`, `RUNNING`, `RETAINED`) of another tree holds.
//!   A conflict also writes one `job.queued` audit row per job and resource
//!   naming the kind, the redacted key and the holder. Otherwise `None`.
//!
//! `DiskIoLevel::Unknown`, a job without claims and a claim held only by
//! the job's own ancestry are never held. Nothing here touches a running
//! job, writes a permit or starts a process: a held job is granted through
//! the unchanged admission path on a later attempt, once.
use super::{polish::HoldInputs, store, store::Entry};
use crate::jobs::{JobError, JobResult};
use arc_ipc::{
    jobs::{JobId, JobSnapshot},
    traffic::{scheduling::ResourceClaim, JobResult as Reply, WaitReason},
    JobClass,
};
use arc_policy::{
    traffic_gate::{DiskIoLevel, GateReason},
    EffectivePolicy, NegotiatedReason,
};
use rusqlite::{params, Connection};

mod conflict;
pub(super) use conflict::held_sequences;
use conflict::{audit, key_digest, Conflict};

pub(super) fn record(
    tx: &Connection,
    job: &JobSnapshot,
    claims: &[ResourceClaim],
    now: u64,
) -> JobResult<()> {
    insert(tx, &job.job_id, claims, now)
}

fn insert(tx: &Connection, job: &JobId, claims: &[ResourceClaim], now: u64) -> JobResult<()> {
    if !claims.iter().all(ResourceClaim::is_valid) {
        return Err(JobError::InvalidRequest);
    }
    for claim in claims {
        tx.execute(
            "INSERT OR IGNORE INTO job_resource_claims(job_id,kind,key_digest,display_key,recorded_at_ms)
             VALUES(?1,?2,?3,?4,?5)",
            params![
                job.as_str(),
                claim.kind.as_str(),
                key_digest(claim.kind.as_str(), &claim.key),
                claim.key,
                now as i64
            ],
        )?;
    }
    Ok(())
}

/// The classes a disk I/O hold applies to (SRS L847): Build and Test.
pub(super) fn disk_held_class(class: JobClass) -> bool {
    matches!(class, JobClass::Build | JobClass::Test)
}

pub(super) fn check(
    connection: &Connection,
    job: &JobSnapshot,
    entry: &Entry,
    effective: &EffectivePolicy,
    inputs: HoldInputs,
    now: u64,
) -> JobResult<Option<Reply>> {
    if entry.state != "QUEUED" {
        return Ok(None);
    }
    let reason = if inputs.disk_io == DiskIoLevel::High
        && disk_held_class(job.classification.classification)
    {
        GateReason::DiskIoPressure
    } else if let Some(found) = Conflict::of(connection, &job.job_id)? {
        audit(connection, &job.job_id, &found, now)?;
        GateReason::ResourceConflict
    } else {
        return Ok(None);
    };
    let (kind, _) = reason.projection();
    crate::policy::learned::record(
        connection,
        &job.job_id,
        effective,
        kind,
        NegotiatedReason::Gate(reason),
        None,
        None,
        now,
    )?;
    store::result(connection, &job.job_id, job, entry, WaitReason::Fifo).map(Some)
}

#[cfg(test)]
#[path = "resource_hold/tests.rs"]
mod tests;
