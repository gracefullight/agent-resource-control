//! The Worktree Janitor's reads of the managed birth records, the owner
//! session and leases, and its two `sweep.metrics` figures. Every function
//! runs on the single writer; none touches the filesystem.
use arc_ipc::sweep::birth::{LEVEL_ATTESTED, LEVEL_PROVEN};
use arc_storage::{
    births,
    jobs::{JobError, JobResult},
};
use rusqlite::{params, Connection};

/// `resource_objects.resource_type` of a linked Git worktree (the CLI's
/// recognizer records births with it).
pub(super) const RESOURCE_TYPE: &str = "git_worktree";
const LEASE_ACTIVE: &str = "ACTIVE";
const LEASE_ENDED: &str = "ENDED";
/// Births recorded by the managed routes; leases with another id are held
/// by other sessions or components and never ended here.
const BIRTH_LEASE_PREFIX: &str = "birth:";
const MAX_OWNED: i64 = 1000;

/// One ownership-proven Worktree from its managed birth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Owned {
    pub(super) resource_id: String,
    pub(super) resource_identity: String,
    pub(super) path: String,
    /// `device:inode` recorded at birth.
    pub(super) file_identity: String,
    pub(super) level: String,
    /// The lease of the first birth (the owner session's).
    pub(super) owner_lease: Option<String>,
    pub(super) source: String,
}

/// Every recorded Worktree birth whose resource is not reclaimed yet.
pub(super) fn owned(connection: &Connection) -> JobResult<Vec<Owned>> {
    let mut statement = connection.prepare(
        concat!(
        "SELECT r.id,r.resource_identity,r.canonical_path,r.canonical_file_identity,r.ownership_level
         FROM resource_objects r WHERE r.resource_type=?1 AND r.ownership_level IN (?2,?3)
         AND r.canonical_path IS NOT NULL AND r.canonical_file_identity IS NOT NULL
         AND EXISTS(SELECT 1 FROM resource_births b WHERE b.resource_id=r.id AND b.sweep_kind='worktree')
         AND NOT EXISTS(SELECT 1 FROM gc_operations g WHERE g.resource_id=r.id
             AND ",
        arc_storage::ledger_kind!("g"),
        "='worktree' AND g.state='VERIFIED')
         ORDER BY r.created_at,r.id LIMIT ?4"
    ),
    )?;
    let rows = statement.query_map(
        params![RESOURCE_TYPE, LEVEL_PROVEN, LEVEL_ATTESTED, MAX_OWNED],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        },
    )?;
    let mut owned = Vec::new();
    for row in rows {
        let (resource_id, resource_identity, path, file_identity, level) = row?;
        let first = births::for_resource(connection, &resource_id)?
            .into_iter()
            .next()
            .ok_or(JobError::StorageFailure)?;
        owned.push(Owned {
            resource_id,
            resource_identity,
            path,
            file_identity,
            level,
            owner_lease: first.lease_id,
            source: first.source,
        });
    }
    Ok(owned)
}

/// Whether any Worktree birth was ever recorded (the kind's one scope).
pub(super) fn has_scope(connection: &Connection) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM resource_births WHERE sweep_kind='worktree')",
        [],
        |r| r.get(0),
    )?)
}

/// Whether `holder` (a session key, else a job id) has a running managed job.
fn running(connection: &Connection, holder: &str) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM job_lifecycle l JOIN jobs j ON j.id=l.job_id
         WHERE l.outcome_kind IS NULL AND (j.id=?1 OR j.session_key=?1))",
        [holder],
        |r| r.get(0),
    )?)
}

/// The live references of one owned Worktree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct References {
    /// The owner session's lease is still held (its session has a running job).
    pub(super) owner_active: bool,
    /// Other ACTIVE leases on the resource.
    pub(super) others: u64,
}

/// Read the resource's leases at `now`. A birth lease whose holder has no
/// running managed job has ended: it is marked ENDED (with its end time)
/// first, so the owner session's end is recorded once.
pub(super) fn references(
    connection: &Connection,
    owned: &Owned,
    now: u64,
) -> JobResult<References> {
    let at = i64::try_from(now).map_err(|_| JobError::InvalidRequest)?;
    let mut statement = connection.prepare(
        "SELECT id,process_identity FROM resource_leases WHERE resource_id=?1 AND state=?2
         AND (expires_at IS NULL OR expires_at>?3) ORDER BY acquired_at,id",
    )?;
    let leases = statement
        .query_map(params![owned.resource_id, LEASE_ACTIVE, at], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut references = References::default();
    for (id, holder) in leases {
        let birth = id.starts_with(BIRTH_LEASE_PREFIX);
        let live = match (birth, holder.as_deref()) {
            (true, Some(holder)) => running(connection, holder)?,
            (true, None) => false,
            (false, _) => true,
        };
        if !live {
            connection.execute(
                "UPDATE resource_leases SET state=?2,expires_at=?3 WHERE id=?1 AND state=?4",
                params![id, LEASE_ENDED, at, LEASE_ACTIVE],
            )?;
        } else if owned.owner_lease.as_deref() == Some(id.as_str()) {
            references.owner_active = true;
        } else {
            references.others += 1;
        }
    }
    Ok(references)
}

/// `worktree.disk.footprint_bytes` (MET-011): the allocated bytes measured
/// by the latest pass of every agent-owned Worktree still present. Main and
/// unverified worktrees, removed ones and a changed path add nothing.
pub(super) fn footprint_bytes(connection: &Connection) -> JobResult<u64> {
    let sum: i64 = connection.query_row(
        concat!(
            "SELECT COALESCE(SUM(g.estimated_bytes),0) FROM gc_operations g
         JOIN resource_objects r ON r.id=g.resource_id
         WHERE ",
            arc_storage::ledger_kind!("g"),
            "='worktree' AND g.state IN ('DISCOVERED','ELIGIBLE')
         AND r.ownership_level IN (?1,?2) AND COALESCE(g.protection_reason,'')<>?3"
        ),
        params![
            LEVEL_PROVEN,
            LEVEL_ATTESTED,
            arc_ipc::sweep::owned::PROTECTION_PATH_CHANGED
        ],
        |r| r.get(0),
    )?;
    u64::try_from(sum).map_err(|_| JobError::StorageFailure)
}

/// `gc.worktree.removed` (MET-021): one per verified Worktree removal, read
/// from the `gc.delete.completed` audit rows of the kind.
pub(super) fn removed(connection: &Connection) -> JobResult<u64> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM audit_events WHERE event_type='gc.delete.completed'
         AND json_valid(payload_redacted_json)
         AND json_extract(payload_redacted_json,'$.kind')='worktree'",
        [],
        |r| r.get(0),
    )?;
    u64::try_from(count).map_err(|_| JobError::StorageFailure)
}

/// Claims and revalidations of this kind interrupted by a restart.
pub(super) fn interrupted(connection: &Connection) -> JobResult<Vec<String>> {
    let mut statement = connection.prepare(concat!(
        "SELECT id FROM gc_operations WHERE ",
        arc_storage::ledger_kind!(),
        "='worktree'
         AND state IN ('CLAIMED','REVALIDATED') ORDER BY updated_at,id"
    ))?;
    let ids = statement.query_map([], |row| row.get(0))?;
    ids.collect::<Result<_, _>>().map_err(Into::into)
}
