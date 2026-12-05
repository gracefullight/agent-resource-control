//! TRF-017 conflict lookup and its audit row; TRF-012/TRF-017 held-entry
//! listing for queue-head selection.
use super::disk_held_class;
use super::HoldInputs;
use crate::jobs::{JobError, JobResult};
use arc_ipc::{jobs::JobId, JobClass};
use arc_policy::traffic_gate::{DiskIoLevel, GateReason};
use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of `<kind>:<key>`, 64 lowercase hex digits.
pub(super) fn key_digest(kind: &str, key: &str) -> String {
    hex(&Sha256::digest(format!("{kind}:{key}").as_bytes()))
}

/// The job's ancestry contexts (its inherited context and that context's
/// own inherited contexts), then every claim of the job that a granted or
/// running entry outside that ancestry holds. A reused entry whose root is
/// an ancestor is the same tree. Bounded by the claim and depth limits.
const CONFLICTS: &str = "WITH RECURSIVE ancestry(context, depth) AS (
       SELECT inherited_context, 0 FROM traffic_entries
       WHERE job_id=?1 AND inherited_context IS NOT NULL
       UNION
       SELECT t.inherited_context, a.depth + 1 FROM traffic_entries t
       JOIN ancestry a ON t.context=a.context
       WHERE t.inherited_context IS NOT NULL AND a.depth < 64),
     ancestors(job_id) AS (
       SELECT job_id FROM traffic_entries WHERE context IN (SELECT context FROM ancestry))
     SELECT mine.kind, mine.display_key, mine.key_digest, held.job_id
     FROM job_resource_claims mine
     JOIN job_resource_claims other
       ON other.kind=mine.kind AND other.key_digest=mine.key_digest AND other.job_id<>mine.job_id
     JOIN traffic_entries held
       ON held.job_id=other.job_id AND held.state IN ('RESERVED','RUNNING','RETAINED')
     WHERE mine.job_id=?1
       AND held.job_id NOT IN (SELECT job_id FROM ancestors)
       AND (held.root_job_id IS NULL OR held.root_job_id NOT IN (SELECT job_id FROM ancestors))
     ORDER BY held.sequence, mine.kind, mine.display_key LIMIT 1";

/// One claim of a waiting job and the job that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Conflict {
    pub kind: String,
    pub display_key: String,
    pub key_digest: String,
    pub holder: String,
}

impl Conflict {
    pub(super) fn of(connection: &Connection, job: &JobId) -> JobResult<Option<Self>> {
        Ok(connection
            .query_row(CONFLICTS, [job.as_str()], |row| {
                Ok(Self {
                    kind: row.get(0)?,
                    display_key: row.get(1)?,
                    key_digest: row.get(2)?,
                    holder: row.get(3)?,
                })
            })
            .optional()?)
    }
}

/// One `job.queued` audit row per waiting job and resource: the reason
/// `resource_conflict`, the resource kind, its redacted key and the holder.
/// A repeated poll of the same conflict adds no row.
pub(super) fn audit(
    connection: &Connection,
    job: &JobId,
    conflict: &Conflict,
    now: u64,
) -> JobResult<()> {
    let id = format!(
        "rc-{}",
        &hex(&Sha256::digest(
            format!("{}:{}", job.as_str(), conflict.key_digest).as_bytes()
        ))[..32]
    );
    crate::audit::append_once(
        connection,
        &id,
        &crate::audit::Event {
            class: crate::audit::Class::JobQueued,
            severity: crate::audit::Severity::Info,
            entity_id: Some(job.as_str().to_owned()),
            payload_redacted: Some(serde_json::json!({
                "reason": GateReason::ResourceConflict.as_str(),
                "resource_kind": conflict.kind,
                "resource_key": conflict.display_key,
                "holder_job_id": conflict.holder,
            })),
            created_at_ms: now,
        },
    )
}

/// The sequences of the QUEUED entries a hold check would hold now, in
/// queue order: Build and Test entries while disk I/O pressure is High, and
/// entries with a conflicting claim. For queue-head selection, so a held
/// entry never stands ahead of jobs it does not concern.
pub(in crate::jobs::traffic) fn held_sequences(
    connection: &Connection,
    inputs: HoldInputs,
) -> JobResult<Vec<u64>> {
    let mut statement = connection.prepare(
        "SELECT t.sequence, t.job_id, j.job_class,
                EXISTS(SELECT 1 FROM job_resource_claims c WHERE c.job_id=t.job_id)
         FROM traffic_entries t JOIN jobs j ON j.id=t.job_id
         WHERE t.state='QUEUED' ORDER BY t.sequence",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, bool>(3)?,
        ))
    })?;
    let mut held = Vec::new();
    for row in rows {
        let (sequence, job, class, claims) = row?;
        let class: Option<JobClass> = serde_json::from_value(serde_json::Value::String(class)).ok();
        let disk = inputs.disk_io == DiskIoLevel::High && class.is_some_and(disk_held_class);
        let job = JobId::try_from(job).map_err(|_| JobError::StorageFailure)?;
        if disk || (claims && Conflict::of(connection, &job)?.is_some()) {
            held.push(u64::try_from(sequence).map_err(|_| JobError::StorageFailure)?);
        }
    }
    Ok(held)
}
