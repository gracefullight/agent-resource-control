//! The shared GC operation ledger of the Phase 3 sweeps (SRS 12.11, 12.12).
//!
//! Built on the Phase 0 tables: `resource_objects` holds one row per
//! (resource_type, resource_identity), its unique index is the claim lock,
//! and `gc_operations` holds exactly one ledger row per resource
//! (`idx_gc_ledger_resource`, migration 0015). A ledger row's kind is in
//! one of three columns, read only through [`kind`] (`ledger_kind!`);
//! Process Reaper decision rows keep all three NULL and are never read here.
//!
//! States: DISCOVERED -> ELIGIBLE -> CLAIMED -> REVALIDATED -> DELETING ->
//! VERIFIED or FAILED. Every transition is a compare-and-set on the current
//! state inside a savepoint, so two passes can never both claim, and each
//! transition writes its existing `gc.*` audit row atomically. Claiming and
//! entering DELETING read [`crate::sweep_switch::gate`] in the same
//! transaction. A delete error is retried with exponential backoff up to
//! [`MAX_ATTEMPTS`]; a protection reason stops at once and is re-evaluated by
//! the next pass. [`recover`] hands each DELETING row of one kind to that
//! lane's [`DeletingVerifier`] after a restart.
use crate::{
    audit::{self, Class, Event, Severity},
    jobs::{JobError, JobResult},
    sweep_switch::{self, Gate},
};
use arc_ipc::sweep::{ActivityEntry, GcState, SweepKind};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Delete attempts before a resource is no longer retried.
pub const MAX_ATTEMPTS: u32 = 5;
/// First retry delay; doubles per failed attempt.
pub const BASE_BACKOFF_MS: u64 = 60 * 60 * 1000;
pub const MAX_BACKOFF_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const MAX_MS: u64 = arc_ipc::jobs::MAX_TIMESTAMP;

/// The retry delay after `attempts` failed delete attempts (>= 1).
pub fn backoff_ms(attempts: u32) -> u64 {
    let shift = attempts.saturating_sub(1).min(20);
    BASE_BACKOFF_MS
        .saturating_mul(1 << shift)
        .min(MAX_BACKOFF_MS)
}

/// What a lane found. Paths in `masked_path` and the audit rows are masked;
/// `canonical_path` stays in `resource_objects` for revalidation only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub kind: SweepKind,
    pub resource_type: String,
    pub resource_identity: String,
    pub canonical_path: Option<String>,
    pub canonical_file_identity: Option<String>,
    pub ownership_level: String,
    pub ownership_evidence: String,
    pub gc_reason: String,
    pub catalogue_class: String,
    pub masked_path: String,
    pub last_activity_at_ms: Option<u64>,
    pub last_activity_evidence: String,
    pub estimated: bool,
    pub estimated_bytes: Option<u64>,
}

/// One ledger row with its resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    pub id: String,
    pub kind: SweepKind,
    pub resource_type: String,
    pub resource_identity: String,
    pub canonical_path: Option<String>,
    pub canonical_file_identity: Option<String>,
    pub state: GcState,
    pub attempt_count: u32,
    pub next_attempt_at_ms: Option<u64>,
    pub catalogue_class: String,
    pub masked_path: String,
    pub last_activity_at_ms: Option<u64>,
    pub last_activity_evidence: String,
    pub estimated: bool,
    pub estimated_bytes: Option<u64>,
    pub reclaimed_bytes: Option<u64>,
    pub protection_reason: Option<String>,
    pub error_code: Option<String>,
    pub updated_at_ms: u64,
}

/// The result of [`discover`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Discovery {
    /// A new or re-opened DISCOVERED row; `gc.candidate.found` was written.
    Found(LedgerRow),
    /// Already DISCOVERED or ELIGIBLE; its evidence was refreshed.
    Refreshed(LedgerRow),
    /// Another pass holds the claim; nothing changed.
    InFlight(LedgerRow),
    /// A failed delete waits for its backoff; nothing changed.
    BackingOff(LedgerRow),
    /// [`MAX_ATTEMPTS`] reached; the resource is not retried.
    Exhausted(LedgerRow),
}
impl Discovery {
    pub fn row(&self) -> &LedgerRow {
        match self {
            Self::Found(row)
            | Self::Refreshed(row)
            | Self::InFlight(row)
            | Self::BackingOff(row)
            | Self::Exhausted(row) => row,
        }
    }
}

/// The result of [`claim`] and [`deleting`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    Claimed,
    /// The destructive gate is closed; the row is unchanged.
    Gated(Gate),
    /// The row was not in the expected state (another pass won).
    Lost,
}

/// Why a row ends FAILED.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Stop at once without deleting (`path changed`, `active process`,
    /// `permission denied` ...). Not counted as an attempt; the next pass
    /// re-evaluates the resource.
    Protected(String),
    /// A delete error, counted against [`MAX_ATTEMPTS`] with backoff.
    /// `reclaimed_bytes` records a partial success.
    Error {
        code: String,
        reclaimed_bytes: Option<u64>,
    },
}

/// A lane's check of one DELETING row after a restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryVerdict {
    /// The resource is gone: the delete completed before the crash.
    Deleted { reclaimed_bytes: u64 },
    /// The identity changed since the claim: never delete it.
    IdentityChanged,
    /// Same identity, still present: the lane may continue deleting.
    Resume,
    /// The check itself failed; counted as a delete error.
    Failed(String),
}

/// Implemented per lane for its own [`SweepKind`].
pub trait DeletingVerifier {
    fn kind(&self) -> SweepKind;
    fn verify(&self, row: &LedgerRow) -> RecoveryVerdict;
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecoveryReport {
    pub verified: Vec<String>,
    pub protected: Vec<String>,
    pub failed: Vec<String>,
    /// Rows left DELETING for the lane to continue.
    pub resume: Vec<LedgerRow>,
}

fn valid_now(now: u64) -> JobResult<()> {
    (now <= MAX_MS)
        .then_some(())
        .ok_or(JobError::InvalidRequest)
}
fn unsigned(value: Option<i64>) -> JobResult<Option<u64>> {
    value
        .map(|v| u64::try_from(v).map_err(|_| JobError::StorageFailure))
        .transpose()
}

/// Run `f` atomically: inside the caller's transaction or on its own.
fn atomic<T>(connection: &Connection, f: impl FnOnce() -> JobResult<T>) -> JobResult<T> {
    connection.execute_batch("SAVEPOINT arc_gc_ledger")?;
    match f() {
        Ok(value) => {
            connection.execute_batch("RELEASE arc_gc_ledger")?;
            Ok(value)
        }
        Err(error) => {
            connection.execute_batch("ROLLBACK TO arc_gc_ledger; RELEASE arc_gc_ledger")?;
            Err(error)
        }
    }
}

const SELECT: &str = concat!(
    "SELECT g.id,",
    crate::ledger_kind!("g"),
    ",r.resource_type,r.resource_identity,
    r.canonical_path,r.canonical_file_identity,g.state,g.attempt_count,g.next_attempt_at,
    g.catalogue_class,g.masked_path,g.last_activity_at,g.last_activity_evidence,g.estimated,
    g.estimated_bytes,g.reclaimed_allocated_bytes,g.protection_reason,g.error_code,g.updated_at
    FROM gc_operations g JOIN resource_objects r ON r.id=g.resource_id
    WHERE ",
    crate::ledger_kind!("g"),
    " IS NOT NULL"
);

fn rows(
    connection: &Connection,
    filter: &str,
    args: &[&dyn rusqlite::ToSql],
) -> JobResult<Vec<LedgerRow>> {
    let mut statement = connection.prepare(&format!("{SELECT} {filter}"))?;
    let raw = statement.query_map(args, |r| {
        Ok((
            (
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, Option<i64>>(8)?,
            ),
            (
                r.get::<_, Option<String>>(9)?,
                r.get::<_, Option<String>>(10)?,
                r.get::<_, Option<i64>>(11)?,
                r.get::<_, Option<String>>(12)?,
                r.get::<_, i64>(13)?,
                r.get::<_, Option<i64>>(14)?,
                r.get::<_, Option<i64>>(15)?,
                r.get::<_, Option<String>>(16)?,
                r.get::<_, Option<String>>(17)?,
                r.get::<_, Option<i64>>(18)?,
            ),
        ))
    })?;
    raw.map(|row| {
        let ((id, kind, rtype, identity, path, file, state, attempts, next), rest) = row?;
        let (class, masked, last, evidence, estimated, est, reclaimed, protection, error, at) =
            rest;
        Ok(LedgerRow {
            id,
            kind: SweepKind::parse(&kind).ok_or(JobError::StorageFailure)?,
            resource_type: rtype,
            resource_identity: identity,
            canonical_path: path,
            canonical_file_identity: file,
            state: GcState::parse(&state).ok_or(JobError::StorageFailure)?,
            attempt_count: u32::try_from(attempts).map_err(|_| JobError::StorageFailure)?,
            next_attempt_at_ms: unsigned(next)?,
            catalogue_class: class.unwrap_or_default(),
            masked_path: masked.unwrap_or_default(),
            last_activity_at_ms: unsigned(last)?,
            last_activity_evidence: evidence.unwrap_or_default(),
            estimated: estimated != 0,
            estimated_bytes: unsigned(est)?,
            reclaimed_bytes: unsigned(reclaimed)?,
            protection_reason: protection,
            error_code: error,
            updated_at_ms: unsigned(at)?.unwrap_or(0),
        })
    })
    .collect()
}

/// One ledger row by its id.
pub fn get(connection: &Connection, id: &str) -> JobResult<Option<LedgerRow>> {
    Ok(rows(connection, "AND g.id=?1", &[&id])?.into_iter().next())
}

/// The ledger row of one resource, if any.
pub fn find(
    connection: &Connection,
    resource_type: &str,
    resource_identity: &str,
) -> JobResult<Option<LedgerRow>> {
    Ok(rows(
        connection,
        "AND r.resource_type=?1 AND r.resource_identity=?2",
        &[&resource_type, &resource_identity],
    )?
    .into_iter()
    .next())
}

fn required(connection: &Connection, id: &str) -> JobResult<LedgerRow> {
    get(connection, id)?.ok_or(JobError::InvalidRequest)
}

fn audit_row(
    connection: &Connection,
    class: Class,
    severity: Severity,
    row: &LedgerRow,
    extra: Value,
    now: u64,
) -> JobResult<()> {
    let mut payload = json!({
        "kind": row.kind.as_str(),
        "resource_type": row.resource_type,
        "catalogue_class": row.catalogue_class,
        "masked_path": row.masked_path,
        "state": row.state.as_str(),
        "estimated": row.estimated,
    });
    if let (Value::Object(target), Value::Object(source)) = (&mut payload, extra) {
        target.extend(source);
    }
    audit::append(
        connection,
        &Event {
            class,
            severity,
            entity_id: Some(row.id.clone()),
            payload_redacted: Some(payload),
            created_at_ms: now,
        },
    )
}

fn refresh(
    connection: &Connection,
    id: &str,
    c: &Candidate,
    state: GcState,
    now: u64,
) -> JobResult<()> {
    connection.execute(
        "UPDATE gc_operations SET state=?2,gc_reason=?3,ownership_evidence=?4,catalogue_class=?5,
         masked_path=?6,last_activity_at=?7,last_activity_evidence=?8,estimated=?9,
         estimated_bytes=?10,protection_reason=NULL,error_code=NULL,updated_at=?11 WHERE id=?1",
        params![
            id,
            state.as_str(),
            c.gc_reason,
            c.ownership_evidence,
            c.catalogue_class,
            c.masked_path,
            c.last_activity_at_ms.map(|v| v as i64),
            c.last_activity_evidence,
            c.estimated,
            c.estimated_bytes.map(|v| v as i64),
            now as i64
        ],
    )?;
    Ok(())
}

/// Record a candidate. Creates its resource and ledger row on first sight,
/// re-opens a VERIFIED row or a FAILED row whose backoff has elapsed, and
/// leaves a claimed row untouched.
pub fn discover(connection: &Connection, c: &Candidate, now: u64) -> JobResult<Discovery> {
    valid_now(now)?;
    if c.resource_type.is_empty() || c.resource_identity.is_empty() || c.masked_path.is_empty() {
        return Err(JobError::InvalidRequest);
    }
    atomic(connection, || {
        let resource: Option<String> = connection
            .query_row(
                "SELECT id FROM resource_objects WHERE resource_type=?1 AND resource_identity=?2",
                params![c.resource_type, c.resource_identity],
                |r| r.get(0),
            )
            .optional()?;
        let resource = match resource {
            Some(id) => {
                connection.execute(
                    "UPDATE resource_objects SET canonical_path=?2,canonical_file_identity=?3,
                     ownership_level=?4,last_active_at=?5 WHERE id=?1",
                    params![
                        id,
                        c.canonical_path,
                        c.canonical_file_identity,
                        c.ownership_level,
                        c.last_activity_at_ms.map(|v| v as i64)
                    ],
                )?;
                id
            }
            None => connection.query_row(
                "INSERT INTO resource_objects(id,resource_type,resource_identity,canonical_path,
                 canonical_file_identity,ownership_level,created_at,last_active_at,protected,state)
                 VALUES(lower(hex(randomblob(16))),?1,?2,?3,?4,?5,?6,?7,0,'TRACKED') RETURNING id",
                params![
                    c.resource_type,
                    c.resource_identity,
                    c.canonical_path,
                    c.canonical_file_identity,
                    c.ownership_level,
                    now as i64,
                    c.last_activity_at_ms.map(|v| v as i64)
                ],
                |r| r.get(0),
            )?,
        };
        let existing = find(connection, &c.resource_type, &c.resource_identity)?;
        let Some(row) = existing else {
            let [legacy, ext, gc] = kind::columns(c.kind);
            let id: String = connection.query_row(
                "INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,ledger_kind,
                 ledger_kind_ext,ledger_kind_gc,updated_at) VALUES(lower(hex(randomblob(16))),?1,?2,?3,
                 'DISCOVERED',?4,?5,?6,?7) RETURNING id",
                params![resource, c.gc_reason, c.ownership_evidence, legacy, ext, gc, now as i64],
                |r| r.get(0),
            )?;
            refresh(connection, &id, c, GcState::Discovered, now)?;
            let row = required(connection, &id)?;
            audit_row(
                connection,
                Class::GcCandidateFound,
                Severity::Info,
                &row,
                json!({"estimated_bytes": c.estimated_bytes}),
                now,
            )?;
            return Ok(Discovery::Found(row));
        };
        if row.kind != c.kind {
            return Err(JobError::Conflict);
        }
        match row.state {
            state if state.in_flight() => Ok(Discovery::InFlight(row)),
            GcState::Failed
                if row.protection_reason.is_none() && row.next_attempt_at_ms.is_none() =>
            {
                Ok(Discovery::Exhausted(row))
            }
            GcState::Failed if row.next_attempt_at_ms.is_some_and(|at| at > now) => {
                Ok(Discovery::BackingOff(row))
            }
            GcState::Discovered | GcState::Eligible => {
                refresh(connection, &row.id, c, GcState::Discovered, now)?;
                Ok(Discovery::Refreshed(required(connection, &row.id)?))
            }
            _ => {
                refresh(connection, &row.id, c, GcState::Discovered, now)?;
                connection.execute(
                    "UPDATE gc_operations SET reclaimed_allocated_bytes=NULL,started_at=NULL,
                     ended_at=NULL,next_attempt_at=NULL WHERE id=?1",
                    [&row.id],
                )?;
                let row = required(connection, &row.id)?;
                audit_row(
                    connection,
                    Class::GcCandidateFound,
                    Severity::Info,
                    &row,
                    json!({"estimated_bytes": c.estimated_bytes}),
                    now,
                )?;
                Ok(Discovery::Found(row))
            }
        }
    })
}

/// Conversation-cache contract: the one ledger-kind expression.
#[path = "gc_ledger/kind.rs"]
pub mod kind;
/// Conversation-cache contract: the single outcome recording point (Lane C).
#[path = "gc_ledger/outcomes.rs"]
pub mod outcomes;
#[path = "gc_ledger/transitions.rs"]
mod transitions;
pub use transitions::*;
#[path = "gc_ledger/recovery.rs"]
mod recovery;
pub use recovery::*;
/// Headless-Sweeper contract: the per-scope observation behind
/// `sweep.inventory` and `gc.candidates.count` (owned by the headless lane).
#[path = "gc_ledger/observation.rs"]
pub mod observation;

#[cfg(test)]
#[path = "gc_ledger/tests.rs"]
pub(crate) mod tests;
