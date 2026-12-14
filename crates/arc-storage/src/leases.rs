//! Owner leases of merged resources (SWP-024, NFR-021 item 2; Lane A of the
//! phase-3-closeout contract).
//!
//! [`crate::births::record`] puts births that resolve to the same
//! `(resource_type, resource_identity)` on one `resource_objects` row and
//! writes one `resource_leases` row per holder (`birth:{resource}:{holder}`,
//! the holder being the session key, else the job id); each birth row keeps
//! the holder's PID, start token and boot id. A holder's vendor is the
//! `jobs` row of its newest birth on the resource. No migration is needed.
//!
//! - [`owners`] lists every owner of one resource from those leases and
//!   births, never from `resource_objects.owner_session_id` alone (which
//!   holds only the first session).
//! - [`active_birth_leases`] lists the ACTIVE birth leases a kind's restart
//!   and pass reconciliation re-reads; the caller probes each holder by OS
//!   PID and start time off the writer.
//! - [`release`] ends one ACTIVE lease whose holder is no longer live and
//!   appends one `session.closed` audit row for it in the same transaction.
//!   The row names the resource, the kind, the vendor and the cause; it
//!   never carries the holder (an opaque session digest) or a path.
use crate::{
    audit::{self, Class, Event, Severity},
    births,
    jobs::{JobError, JobResult},
};
use arc_ipc::sweep::SweepKind;
use rusqlite::{params, Connection, OptionalExtension};

pub const LEASE_ACTIVE: &str = births::LEASE_ACTIVE;
pub const LEASE_ENDED: &str = births::LEASE_ENDED;
/// Leases written by the managed birth routes; any other lease belongs to
/// another component and is never released here.
pub const BIRTH_LEASE_PREFIX: &str = "birth:";
/// The holder's process exited (its recorded PID is gone).
pub const CAUSE_EXITED: &str = "holder exited";
/// The holder's recorded PID now names another process (a different start
/// time): the PID was reused, so the recorded holder is gone.
pub const CAUSE_PID_REUSED: &str = "holder pid reused";

/// One owner session of a resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    /// The lease holder: the session key, else the job id.
    pub holder: String,
    /// The vendor recorded on the holder's job (`claude-code`, `codex`, ...).
    pub vendor: Option<String>,
    pub active: bool,
}

/// One ACTIVE birth lease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveLease {
    pub id: String,
    pub resource_id: String,
    pub holder: String,
}

/// The vendor of `holder`'s newest birth on `resource_id`.
pub fn vendor_of(
    connection: &Connection,
    resource_id: &str,
    holder: &str,
) -> JobResult<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT COALESCE(j.vendor_codex,j.vendor,j.vendor_ext) FROM (
               SELECT job_id,observed_at FROM resource_births
               WHERE resource_id=?1 AND COALESCE(session_key,job_id)=?2
               UNION ALL SELECT job_id,observed_at FROM resource_births_gc
               WHERE resource_id=?1 AND COALESCE(session_key,job_id)=?2
             ) b JOIN jobs j ON j.id=b.job_id ORDER BY b.observed_at DESC LIMIT 1",
            params![resource_id, holder],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

/// Every owner of one resource, in lease order (oldest first).
pub fn owners(connection: &Connection, resource_id: &str) -> JobResult<Vec<Owner>> {
    let mut statement = connection.prepare(
        "SELECT process_identity,state FROM resource_leases WHERE resource_id=?1
         AND substr(id,1,6)=?2 AND process_identity IS NOT NULL ORDER BY acquired_at,id",
    )?;
    let rows = statement
        .query_map(params![resource_id, BIRTH_LEASE_PREFIX], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|(holder, state)| {
            Ok(Owner {
                vendor: vendor_of(connection, resource_id, &holder)?,
                active: state == LEASE_ACTIVE,
                holder,
            })
        })
        .collect()
}

/// The owners of the resource a `gc_operations` row names.
pub fn owners_of_ledger(connection: &Connection, ledger_id: &str) -> JobResult<Vec<Owner>> {
    let resource: Option<String> = connection
        .query_row(
            "SELECT resource_id FROM gc_operations WHERE id=?1",
            [ledger_id],
            |r| r.get(0),
        )
        .optional()?;
    match resource {
        Some(resource) => owners(connection, &resource),
        None => Ok(Vec::new()),
    }
}

/// The ACTIVE birth leases on resources of the given types that have a
/// birth of `kind`, oldest first.
pub fn active_birth_leases(
    connection: &Connection,
    kind: SweepKind,
    resource_types: &[&str],
) -> JobResult<Vec<ActiveLease>> {
    let mut statement = connection.prepare(&format!(
        "SELECT l.id,l.resource_id,l.process_identity FROM resource_leases l
         JOIN resource_objects r ON r.id=l.resource_id
         WHERE l.state=?1 AND substr(l.id,1,6)=?2 AND l.process_identity IS NOT NULL
         AND r.resource_type IN (SELECT value FROM json_each(?3))
         AND EXISTS(SELECT 1 FROM {} b WHERE b.resource_id=r.id AND b.sweep_kind=?4)
         ORDER BY l.acquired_at,l.id",
        births::table(kind)
    ))?;
    let types = serde_json::to_string(resource_types).map_err(|_| JobError::InvalidRequest)?;
    let rows = statement.query_map(
        params![LEASE_ACTIVE, BIRTH_LEASE_PREFIX, types, kind.as_str()],
        |r| {
            Ok(ActiveLease {
                id: r.get(0)?,
                resource_id: r.get(1)?,
                holder: r.get(2)?,
            })
        },
    )?;
    rows.collect::<Result<_, _>>().map_err(Into::into)
}

/// End one ACTIVE birth lease and audit it (`session.closed`) in the
/// caller's transaction. Returns false when the lease was not ACTIVE (it is
/// left as it is and nothing is audited).
pub fn release(
    connection: &Connection,
    lease_id: &str,
    kind: SweepKind,
    cause: &str,
    now: u64,
) -> JobResult<bool> {
    if !lease_id.starts_with(BIRTH_LEASE_PREFIX)
        || ![CAUSE_EXITED, CAUSE_PID_REUSED].contains(&cause)
    {
        return Err(JobError::InvalidRequest);
    }
    let at = i64::try_from(now).map_err(|_| JobError::InvalidRequest)?;
    let lease: Option<(String, String)> = connection
        .query_row(
            "SELECT resource_id,process_identity FROM resource_leases WHERE id=?1 AND state=?2
             AND process_identity IS NOT NULL",
            params![lease_id, LEASE_ACTIVE],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((resource_id, holder)) = lease else {
        return Ok(false);
    };
    connection.execute(
        "UPDATE resource_leases SET state=?2,expires_at=?3 WHERE id=?1 AND state=?4",
        params![lease_id, LEASE_ENDED, at, LEASE_ACTIVE],
    )?;
    let vendor = vendor_of(connection, &resource_id, &holder)?;
    audit::append(
        connection,
        &Event {
            class: Class::SessionClosed,
            severity: Severity::Info,
            entity_id: Some(resource_id),
            payload_redacted: Some(serde_json::json!({
                "kind": kind.as_str(),
                "lease": "released",
                "lease_state": LEASE_ENDED,
                "reason": cause,
                "vendor": vendor,
            })),
            created_at_ms: now,
        },
    )?;
    Ok(true)
}
