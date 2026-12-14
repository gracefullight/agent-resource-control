//! Managed birth records of the ownership-proven sweep kinds (migration
//! 0016; owned-resources contract, wave 1).
//!
//! [`record`] joins one accepted `sweep.birth` report to the existing
//! tables in one immediate transaction: the resource's `resource_objects`
//! row (created on first sight, or the same row on a repeat), one ACTIVE
//! `resource_leases` row for the tracked session (`process_identity` holds
//! the session key, else the job id; a released lease of the same holder is
//! made ACTIVE again) and one `resource_births` row. A claim made by
//! starting (`lease_open`) is recorded like any other birth: it arrives
//! before the command exits, so a child killed while it ran still left the
//! resource it held on record. A resource that already holds a different
//! `device:inode` is a conflict, never overwritten.
//!
//! Owner merge (SWP-024): births of several sessions, of any vendor, that
//! resolve to the same `(resource_type, resource_identity)` share the one
//! row, each with its own lease. When their ownership levels differ the
//! row keeps the weaker one ([`weaker`]), so the merged candidate is never
//! better proven than its least proven owner; every owner's birth and lease
//! is still recorded. [`for_resource`] reads the births of one resource for
//! the lanes. The caller has already verified the reporting wrapper
//! ([`job_observed_by`]).
//!
//! Conversation-cache contract: `conversation` and `cache` births are stored
//! in `resource_births_gc` (migration 0017, same columns; [`table`]), and
//! [`for_resource`] reads both tables.
use crate::jobs::{JobError, JobResult};
use arc_ipc::{
    jobs::ProcessIdentity,
    sweep::{birth::BirthReport, SweepKind},
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

pub const LEASE_ACTIVE: &str = "ACTIVE";
pub const LEASE_ENDED: &str = "ENDED";
pub const STATE_TRACKED: &str = "TRACKED";

/// One stored birth, as the lanes read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Birth {
    pub id: String,
    pub resource_id: String,
    pub kind: SweepKind,
    pub source: String,
    pub job_id: String,
    pub session_key: Option<String>,
    pub lease_id: Option<String>,
    pub ownership_level: String,
    pub process: Option<ProcessIdentity>,
    pub uid: u32,
    pub executable: Option<String>,
    pub exit_code: Option<i32>,
    pub evidence: Vec<String>,
    pub observed_at_ms: u64,
}

/// The births table of `kind`.
pub const fn table(kind: SweepKind) -> &'static str {
    match kind {
        SweepKind::Conversation | SweepKind::Cache => "resource_births_gc",
        _ => "resource_births",
    }
}

/// The rank of an ownership level: PROVEN above ATTESTED above anything
/// else (INFERRED, UNKNOWN).
const fn rank(level: &str) -> u8 {
    match level.as_bytes() {
        b"PROVEN" => 2,
        b"ATTESTED" => 1,
        _ => 0,
    }
}

/// The weaker of two ownership levels (fail-safe merge of owners).
pub fn weaker<'a>(a: &'a str, b: &'a str) -> &'a str {
    if rank(b) < rank(a) {
        b
    } else {
        a
    }
}

fn signed(value: u64) -> JobResult<i64> {
    i64::try_from(value).map_err(|_| JobError::InvalidRequest)
}

/// True when `observer` is the recorded wrapper of `job_id` (its
/// `job_lifecycle` row, written for every registered managed run).
pub fn job_observed_by(
    connection: &Connection,
    job_id: &str,
    observer: &ProcessIdentity,
) -> JobResult<bool> {
    Ok(connection
        .query_row(
            "SELECT 1 FROM job_lifecycle WHERE job_id=?1 AND observer_pid=?2
             AND observer_start_token=?3 AND observer_boot_id=?4",
            params![
                job_id,
                i64::from(observer.pid),
                observer.start_token,
                observer.boot_id
            ],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Record one verified birth; returns the `resource_objects` id.
pub fn record(connection: &mut Connection, report: &BirthReport, now: u64) -> JobResult<String> {
    if !report.is_valid() {
        return Err(JobError::InvalidRequest);
    }
    let (at, observed) = (signed(now)?, signed(report.observed_at_ms)?);
    let claim = &report.claim;
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: Option<(String, Option<String>, String)> = tx
        .query_row(
            "SELECT id,canonical_file_identity,ownership_level FROM resource_objects
             WHERE resource_type=?1 AND resource_identity=?2",
            params![claim.resource_type, claim.resource_identity],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let resource = match existing {
        Some((id, file, level)) => {
            if file != claim.canonical_file_identity {
                return Err(JobError::Conflict);
            }
            let merged = weaker(&level, &claim.ownership_level);
            tx.execute(
                "UPDATE resource_objects SET last_active_at=?2,ownership_level=?3 WHERE id=?1",
                params![id, at, merged],
            )?;
            id
        }
        None => tx.query_row(
            "INSERT INTO resource_objects(id,resource_type,resource_identity,canonical_path,
             canonical_file_identity,owner_session_id,ownership_level,created_at,last_active_at,
             protected,state) VALUES(lower(hex(randomblob(16))),?1,?2,?3,?4,?5,?6,?7,?7,0,?8)
             RETURNING id",
            params![
                claim.resource_type,
                claim.resource_identity,
                claim.canonical_path,
                claim.canonical_file_identity,
                report.session_key,
                claim.ownership_level,
                observed,
                STATE_TRACKED
            ],
            |r| r.get(0),
        )?,
    };
    let holder = report
        .session_key
        .clone()
        .unwrap_or_else(|| report.job_id.as_str().to_owned());
    let lease = match &report.lease_id {
        Some(lease) => lease.clone(),
        None => format!("birth:{resource}:{holder}"),
    };
    // The claim a running child makes by starting (`lease_open`) is recorded
    // here too: it arrives before the exit, so a child killed while it ran
    // still left the resource it held on record.
    tx.execute(
        "INSERT INTO resource_leases(id,resource_id,process_identity,acquired_at,last_heartbeat_at,state)
         VALUES(?1,?2,?3,?4,?4,?5) ON CONFLICT(id) DO UPDATE SET state=excluded.state,
         last_heartbeat_at=excluded.last_heartbeat_at,expires_at=NULL
         WHERE resource_leases.resource_id=excluded.resource_id",
        params![lease, resource, holder, at, LEASE_ACTIVE],
    )?;
    let evidence = serde_json::to_string(&claim.evidence).map_err(|_| JobError::InvalidRequest)?;
    let process = claim.process.as_ref();
    tx.execute(
        &format!(
            "INSERT INTO {}(id,resource_id,sweep_kind,source,job_id,session_key,lease_id,
         ownership_level,pid,process_start_token,process_boot_id,uid,executable,exit_code,
         evidence_json,observed_at,recorded_at) VALUES(lower(hex(randomblob(16))),?1,?2,?3,?4,?5,
         ?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
            table(report.kind)
        ),
        params![
            resource,
            report.kind.as_str(),
            report.source.as_str(),
            report.job_id.as_str(),
            report.session_key,
            lease,
            claim.ownership_level,
            process.map(|p| i64::from(p.pid)),
            process.map(|p| p.start_token.clone()),
            process.map(|p| p.boot_id.clone()),
            i64::from(report.uid),
            report.executable,
            report.exit_code,
            evidence,
            observed,
            at
        ],
    )?;
    tx.commit()?;
    Ok(resource)
}

const COLUMNS: &str = "id,resource_id,sweep_kind,source,job_id,session_key,lease_id,
    ownership_level,pid,process_start_token,process_boot_id,uid,executable,exit_code,evidence_json,
    observed_at";

/// The births of one resource, oldest first, from both births tables.
pub fn for_resource(connection: &Connection, resource_id: &str) -> JobResult<Vec<Birth>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {COLUMNS},0 AS t,rowid AS n FROM resource_births WHERE resource_id=?1
         UNION ALL SELECT {COLUMNS},1,rowid FROM resource_births_gc WHERE resource_id=?1
         ORDER BY observed_at,t,n"
    ))?;
    let rows = statement.query_map([resource_id], |r| {
        Ok((
            (
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, String>(7)?,
            ),
            (
                r.get::<_, Option<i64>>(8)?,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, Option<String>>(10)?,
                r.get::<_, i64>(11)?,
                r.get::<_, Option<String>>(12)?,
                r.get::<_, Option<i32>>(13)?,
                r.get::<_, String>(14)?,
                r.get::<_, i64>(15)?,
            ),
        ))
    })?;
    rows.map(|row| {
        let ((id, resource_id, kind, source, job_id, session_key, lease_id, level), rest) = row?;
        let (pid, start, boot, uid, executable, exit_code, evidence, observed) = rest;
        let bad = |_| JobError::StorageFailure;
        let process = match (pid, start, boot) {
            (Some(pid), Some(start_token), Some(boot_id)) => Some(ProcessIdentity {
                pid: u32::try_from(pid).map_err(bad)?,
                start_token,
                boot_id,
            }),
            _ => None,
        };
        Ok(Birth {
            id,
            resource_id,
            kind: SweepKind::parse(&kind).ok_or(JobError::StorageFailure)?,
            source,
            job_id,
            session_key,
            lease_id,
            ownership_level: level,
            process,
            uid: u32::try_from(uid).map_err(bad)?,
            executable,
            exit_code,
            evidence: serde_json::from_str(&evidence).map_err(|_| JobError::StorageFailure)?,
            observed_at_ms: u64::try_from(observed).map_err(bad)?,
        })
    })
    .collect()
}

#[cfg(test)]
#[path = "births/tests.rs"]
mod tests;
