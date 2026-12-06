//! Additive SRS event records in the existing `audit_events` table.
//!
//! Producers construct redacted fields; raw commands, paths, environments,
//! credentials, and vendor session IDs must never be passed to this API.
//! The supplied connection can be a transaction: no commit occurs here.
use crate::jobs::{JobError, JobResult};
use arc_ipc::jobs::MAX_TIMESTAMP;
use rusqlite::{params, Connection};
use serde_json::Value;

/// The finite SRS section 19.1 vocabulary. Existing event names remain valid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    DaemonStarted,
    DaemonStopped,
    AdapterDetected,
    AdapterUnhealthy,
    SessionOpened,
    SessionClosed,
    JobClassified,
    JobQueued,
    JobAdmitted,
    JobCompleted,
    JobFailed,
    ResourcePressure,
    PolicyChanged,
    GcCandidateFound,
    GcCandidateProtected,
    GcDeleteStarted,
    GcDeleteCompleted,
    GcDeleteFailed,
    /// One pre-delete revalidation attempt (SAFE-012; conversation-cache
    /// contract, written by Lane C through `gc_ledger::outcomes`).
    GcCandidateRevalidated,
    SecurityDenied,
    /// One deduplicated `notifications.critical_pressure` alert (payload
    /// reason `pressure_alert`; Phase 4 traffic-polish Lane C).
    PressureAlert,
    /// A client connection closed by its reply write limit after it stopped
    /// reading (payload reason `stalled_connection_closed`; NFR-027).
    ConnectionClosed,
    /// One arm of one `arcctl bench responsiveness` run (entity the run id;
    /// payload the arm's summary; Phase 4 closeout Lane A, MET-029, G-04).
    ResponsivenessArm,
}

impl Class {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DaemonStarted => "daemon.started",
            Self::DaemonStopped => "daemon.stopped",
            Self::AdapterDetected => "adapter.detected",
            Self::AdapterUnhealthy => "adapter.unhealthy",
            Self::SessionOpened => "session.opened",
            Self::SessionClosed => "session.closed",
            Self::JobClassified => "job.classified",
            Self::JobQueued => "job.queued",
            Self::JobAdmitted => "job.admitted",
            Self::JobCompleted => "job.completed",
            Self::JobFailed => "job.failed",
            Self::ResourcePressure => "resource.pressure",
            Self::PolicyChanged => "policy.changed",
            Self::GcCandidateFound => "gc.candidate.found",
            Self::GcCandidateProtected => "gc.candidate.protected",
            Self::GcDeleteStarted => "gc.delete.started",
            Self::GcDeleteCompleted => "gc.delete.completed",
            Self::GcDeleteFailed => "gc.delete.failed",
            Self::GcCandidateRevalidated => "gc.candidate.revalidated",
            Self::SecurityDenied => "security.denied",
            Self::PressureAlert => "resource.pressure.alert",
            Self::ConnectionClosed => "ipc.connection.closed",
            Self::ResponsivenessArm => "meter.responsiveness.arm",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    Debug,
    Info,
    Warn,
    Error,
}

impl Severity {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

/// Only bounded, already-redacted fields may be supplied by a producer.
pub struct Event {
    pub class: Class,
    pub severity: Severity,
    pub entity_id: Option<String>,
    pub payload_redacted: Option<Value>,
    pub created_at_ms: u64,
}

/// The process's audit observer: called with the writer's connection after
/// every inserted row (not for a deduplicated `append_once` retry), inside the caller's transaction. Installed once by
/// the daemon (`diagnostics.local`, Phase 4 closeout Lane C); none elsewhere.
pub type Observer = fn(&Connection, &Event);
static OBSERVER: std::sync::OnceLock<Observer> = std::sync::OnceLock::new();

/// Install the observer; the first installation wins.
pub fn observe(observer: Observer) {
    let _ = OBSERVER.set(observer);
}

/// Insert exactly one row. A caller holding a transaction retains commit and
/// rollback ownership; independent callers use the daemon's single writer.
pub fn append(connection: &Connection, event: &Event) -> JobResult<()> {
    insert(connection, None, event)
}

/// Insert the row with the caller's stable `id` at most once: a retry of an
/// append whose earlier attempt may have committed adds no second row.
pub fn append_once(connection: &Connection, id: &str, event: &Event) -> JobResult<()> {
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(JobError::InvalidRequest);
    }
    insert(connection, Some(id), event)
}

fn insert(connection: &Connection, id: Option<&str>, event: &Event) -> JobResult<()> {
    if event.created_at_ms > MAX_TIMESTAMP
        || event
            .entity_id
            .as_ref()
            .is_some_and(|id| id.is_empty() || id.len() > 256 || id.chars().any(char::is_control))
    {
        return Err(JobError::InvalidRequest);
    }
    let payload = event
        .payload_redacted
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| JobError::StorageFailure)?;
    if payload.as_ref().is_some_and(|text| text.len() > 8192) {
        return Err(JobError::InvalidRequest);
    }
    let (severity, class, created_at) = (
        event.severity.as_str(),
        event.class.as_str(),
        event.created_at_ms as i64,
    );
    let inserted = match id {
        Some(id) => connection.execute(
            "INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at)
             VALUES(?6,?1,?2,?3,?4,?5) ON CONFLICT(id) DO NOTHING",
            params![severity, class, event.entity_id, payload, created_at, id],
        )?,
        None => connection.execute(
            "INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at)
             VALUES(lower(hex(randomblob(16))),?1,?2,?3,?4,?5)",
            params![severity, class, event.entity_id, payload, created_at],
        )?,
    };
    if let Some(observer) = OBSERVER.get().filter(|_| inserted > 0) {
        observer(connection, event);
    }
    Ok(())
}
