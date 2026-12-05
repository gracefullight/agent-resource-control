//! TRF-020 coalescing and TRF-021 supersession (Lane A). Called only
//! through `polish.rs`, inside the admission transaction.
//!
//! Contract (`.arc-verify/phase-4-traffic-polish/contract.md`):
//! - [`record`] writes one `job_fingerprints` row for a job whose enqueue
//!   carried a fingerprint and, for a job that may become a twin (a Test,
//!   Lint or Typecheck job with a known source tree and coalescible I/O),
//!   one `open` `job_output_spools` row under the ARC data directory. The
//!   spool itself is written by that job's own wrapper.
//! - [`queued`] runs at every admission attempt of a QUEUED job, before any
//!   hold or grant. It answers `Superseded` when a newer job with the same
//!   command digest (argv, cwd, project) but a different known source tree
//!   exists: the job is cancelled before it starts (decision `superseded`).
//!   Otherwise it answers `Joined` when an identical job (identity digest
//!   and source tree) is granted or running with an open, not overflowed
//!   spool: a `job_coalesce_links` row (decision `coalesced`); the joiner
//!   leaves the queue, holds no permit and starts no process.
//! - A job without a fingerprint, with an unknown source tree, of any other
//!   class (Build, deploy, unknown) or not QUEUED is never affected, and
//!   nothing here touches a granted or running job.
use super::store::Entry;
use crate::jobs::{JobError as E, JobResult};
use arc_ipc::{
    jobs::{JobId, JobSnapshot},
    traffic::{scheduling::JobFingerprint, JobResult as Reply},
};
use arc_policy::{traffic_gate::GateReason, DecisionKind as K, EffectivePolicy, NegotiatedReason};
use rusqlite::{params, Connection, OptionalExtension};

/// The job classes that may be coalesced or superseded (`jobs.job_class`).
const ELIGIBLE: &str = "('TEST','LINT','TYPECHECK')";
/// The directory, beside the database, that holds every job's spool.
const SPOOL_DIRECTORY: &str = "spools";
const MAX_SPOOL_PATH: usize = 1024;

pub(super) fn record(
    tx: &Connection,
    job: &JobSnapshot,
    fingerprint: Option<&JobFingerprint>,
    now: u64,
) -> JobResult<()> {
    let Some(fingerprint) = fingerprint else {
        return Ok(());
    };
    if !fingerprint.is_valid() {
        return Err(E::InvalidRequest);
    }
    let tree = fingerprint.source_tree.as_ref();
    tx.execute(
        "INSERT INTO job_fingerprints(job_id,identity_digest,command_digest,tree_head,
           tree_status_digest,coalescible_io,recorded_at_ms) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![
            job.job_id.as_str(),
            fingerprint.identity_digest,
            fingerprint.command_digest,
            tree.map(|t| t.head.as_str()),
            tree.map(|t| t.status_digest.as_str()),
            fingerprint.coalescible_io,
            now as i64
        ],
    )?;
    if tree.is_none() || !fingerprint.coalescible_io || !eligible(tx, &job.job_id)? {
        return Ok(());
    }
    if let Some(path) = spool_path(tx, &job.job_id) {
        tx.execute(
            "INSERT INTO job_output_spools(job_id,spool_path,byte_count,overflowed,state,opened_at_ms)
             VALUES(?1,?2,0,0,'open',?3)",
            params![job.job_id.as_str(), path, now as i64],
        )?;
    }
    Ok(())
}

pub(super) fn queued(
    connection: &Connection,
    job: &JobSnapshot,
    entry: &Entry,
    effective: &EffectivePolicy,
    now: u64,
) -> JobResult<Option<Reply>> {
    if entry.state != "QUEUED" || !eligible(connection, &job.job_id)? {
        return Ok(None);
    }
    let known: Option<bool> = connection
        .query_row(
            "SELECT coalescible_io FROM job_fingerprints WHERE job_id=?1 AND tree_head IS NOT NULL",
            [job.job_id.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(coalescible) = known else {
        return Ok(None);
    };
    if let Some(newer) = newer_command(connection, &job.job_id)? {
        leave_queue(connection, &job.job_id, now)?;
        crate::policy::learned::record(
            connection,
            &job.job_id,
            effective,
            K::Cancel,
            NegotiatedReason::Gate(GateReason::Superseded),
            None,
            None,
            now,
        )?;
        return Ok(Some(Reply::Superseded {
            newer_job_id: newer,
        }));
    }
    if !coalescible {
        return Ok(None);
    }
    let Some(twin) = running_twin(connection, &job.job_id)? else {
        return Ok(None);
    };
    connection.execute(
        "INSERT INTO job_coalesce_links(joiner_job_id,twin_job_id,state,linked_at_ms)
         VALUES(?1,?2,'joined',?3)",
        params![job.job_id.as_str(), twin.as_str(), now as i64],
    )?;
    leave_queue(connection, &job.job_id, now)?;
    crate::policy::learned::record(
        connection,
        &job.job_id,
        effective,
        K::Reuse,
        NegotiatedReason::Gate(GateReason::Coalesced),
        None,
        None,
        now,
    )?;
    Ok(Some(Reply::Joined { twin_job_id: twin }))
}

fn eligible(connection: &Connection, job: &JobId) -> JobResult<bool> {
    Ok(connection.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM jobs WHERE id=?1 AND job_class IN {ELIGIBLE})"),
        [job.as_str()],
        |row| row.get(0),
    )?)
}

/// `<directory of the database>/spools/<job id>`; `None` for a database
/// without a file (in-memory), which therefore never offers a spool.
fn spool_path(connection: &Connection, job: &JobId) -> Option<String> {
    let database = std::path::Path::new(connection.path().filter(|p| !p.is_empty())?);
    let path = database
        .parent()?
        .join(SPOOL_DIRECTORY)
        .join(job.as_str())
        .to_str()?
        .to_owned();
    (path.starts_with('/') && path.len() <= MAX_SPOOL_PATH).then_some(path)
}

/// The newest later-queued job with this job's command digest and a known,
/// different source tree, of an eligible class.
fn newer_command(connection: &Connection, job: &JobId) -> JobResult<Option<JobId>> {
    let newer: Option<String> = connection
        .query_row(
            &format!(
                "SELECT f2.job_id FROM job_fingerprints f1
                 JOIN traffic_entries t1 ON t1.job_id=f1.job_id
                 JOIN job_fingerprints f2 ON f2.command_digest=f1.command_digest AND f2.job_id<>f1.job_id
                 JOIN traffic_entries t2 ON t2.job_id=f2.job_id AND t2.sequence>t1.sequence
                 JOIN jobs j2 ON j2.id=f2.job_id AND j2.job_class IN {ELIGIBLE}
                 WHERE f1.job_id=?1 AND f1.tree_head IS NOT NULL AND f2.tree_head IS NOT NULL
                   AND (f2.tree_head<>f1.tree_head OR f2.tree_status_digest<>f1.tree_status_digest)
                 ORDER BY t2.sequence DESC LIMIT 1"
            ),
            [job.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    newer
        .map(|id| JobId::try_from(id).map_err(|_| E::StorageFailure))
        .transpose()
}

/// The earliest granted or running identical job (same identity digest and
/// source tree, coalescible I/O, no outcome yet) whose spool is open and has
/// not overflowed, and which is not itself a joiner.
fn running_twin(connection: &Connection, job: &JobId) -> JobResult<Option<JobId>> {
    let twin: Option<String> = connection
        .query_row(
            &format!(
                "SELECT f2.job_id FROM job_fingerprints f1
                 JOIN job_fingerprints f2 ON f2.identity_digest=f1.identity_digest
                   AND f2.tree_head=f1.tree_head AND f2.tree_status_digest=f1.tree_status_digest
                   AND f2.job_id<>f1.job_id AND f2.coalescible_io=1
                 JOIN traffic_entries t2 ON t2.job_id=f2.job_id AND t2.state IN ('RESERVED','RUNNING')
                 JOIN jobs j2 ON j2.id=f2.job_id AND j2.job_class IN {ELIGIBLE} AND j2.finished_at IS NULL
                 JOIN job_output_spools s ON s.job_id=f2.job_id AND s.state='open' AND s.overflowed=0
                 WHERE f1.job_id=?1 AND f1.tree_head IS NOT NULL AND f1.coalescible_io=1
                   AND NOT EXISTS(SELECT 1 FROM job_coalesce_links l WHERE l.joiner_job_id=f2.job_id)
                 ORDER BY t2.sequence LIMIT 1"
            ),
            [job.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    twin.map(|id| JobId::try_from(id).map_err(|_| E::StorageFailure))
        .transpose()
}

/// End a QUEUED entry that never held a permit: it leaves the queue as
/// CANCELLED, its unused spool is discarded and its decisions start their
/// retention, as for an ordinary cancellation of a queued job.
fn leave_queue(connection: &Connection, job: &JobId, now: u64) -> JobResult<()> {
    let changed = connection.execute(
        "UPDATE traffic_entries SET state='CANCELLED' WHERE job_id=?1 AND state='QUEUED'",
        [job.as_str()],
    )?;
    if changed != 1 {
        return Err(E::StorageFailure);
    }
    connection.execute(
        "UPDATE job_output_spools SET state='discarded',closed_at_ms=max(opened_at_ms,?2)
         WHERE job_id=?1 AND state='open'",
        params![job.as_str(), now as i64],
    )?;
    crate::policy::mark_terminal(connection, job, now)
}
