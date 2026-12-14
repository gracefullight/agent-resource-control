//! Lane C's reads and writes on the single SQLite writer (SRS 12.6, 12.11).
//!
//! The launch-descendant candidates are the `launch_process` resources the
//! `sweep.birth` route recorded (`resource_objects` + `resource_births` +
//! `resource_leases`, migration 0016). Their owner session has ended when
//! the Managed Launcher's `session.closed` observation for the birth's
//! session key is recorded (`audit_events`, written by the launcher's close
//! watcher); its time starts the grace. Every other ACTIVE lease on the
//! resource is another reference. Each signal is recorded as one
//! `sweep.process.signal` audit row, next to the ledger's `gc.*` rows.
use arc_core::process_identity::ProcessIdentity;
use arc_storage::{
    gc_ledger::{self, LedgerRow},
    jobs::{JobError, JobResult},
};
use rusqlite::{params, Connection, OptionalExtension};

/// The resource type of a launch descendant (`exec/births/process.rs`).
pub(crate) const LAUNCH_PROCESS: &str = "launch_process";
pub(crate) const SESSION_CLOSED: &str = "session.closed";
pub(crate) const SIGNAL_EVENT: &str = "sweep.process.signal";
const BATCH: i64 = 64;

/// One recorded launch descendant with what a pass needs to decide it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Launch {
    pub resource_id: String,
    pub resource_identity: String,
    pub process: ProcessIdentity,
    pub ownership_level: String,
    pub executable: Option<String>,
    pub file_identity: Option<String>,
    pub uid: u32,
    pub source: String,
    pub session_key: Option<String>,
    pub owner_lease: Option<String>,
    /// The process group recorded at birth (`group:<pgid>` evidence).
    pub group: Option<u32>,
    /// When the owner session's close was recorded, on the daemon clock.
    pub closed_at_ms: Option<u64>,
    /// ACTIVE leases other than the owner session's own.
    pub other_leases: u64,
    /// The owner session's own lease is ACTIVE: its child is still running.
    pub owner_lease_active: bool,
    pub ledger: Option<LedgerRow>,
}

fn unsigned(value: i64) -> JobResult<u64> {
    u64::try_from(value).map_err(|_| JobError::StorageFailure)
}

fn group(evidence: &str) -> Option<u32> {
    let labels: Vec<String> = serde_json::from_str(evidence).ok()?;
    labels
        .iter()
        .find_map(|label| label.strip_prefix("group:")?.parse().ok())
}

/// The tracked launch descendants, oldest first, at most one batch.
pub(crate) fn launches(c: &Connection, now: u64) -> JobResult<Vec<Launch>> {
    let mut statement = c.prepare(
        "SELECT r.id,r.resource_identity,r.ownership_level,r.canonical_path,
         r.canonical_file_identity,b.pid,b.process_start_token,b.process_boot_id,b.uid,
         b.source,b.session_key,b.lease_id,b.evidence_json
         FROM resource_objects r JOIN resource_births b ON b.id=(SELECT id FROM resource_births
         WHERE resource_id=r.id AND sweep_kind='process' ORDER BY observed_at,rowid LIMIT 1)
         WHERE r.resource_type=?1 AND r.state='TRACKED' ORDER BY r.created_at,r.id LIMIT ?2",
    )?;
    let rows = statement.query_map(params![LAUNCH_PROCESS, BATCH], |r| {
        Ok((
            (
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ),
            (
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, String>(9)?,
                r.get::<_, Option<String>>(10)?,
                r.get::<_, Option<String>>(11)?,
                r.get::<_, String>(12)?,
            ),
        ))
    })?;
    let mut launches = Vec::new();
    for row in rows {
        let ((id, identity, level, executable, file), rest) = row?;
        let (pid, start, boot, uid, source, session_key, owner_lease, evidence) = rest;
        let (Some(pid), Some(start_token), Some(boot_id)) = (pid, start, boot) else {
            continue;
        };
        let process = ProcessIdentity {
            pid: u32::try_from(pid).map_err(|_| JobError::StorageFailure)?,
            start_token,
            boot_id,
        };
        let closed_at_ms = match &session_key {
            Some(key) => closed_at(c, key)?,
            None => None,
        };
        let other_leases = other_leases(c, &id, owner_lease.as_deref(), now)?;
        let owner_lease_active = match owner_lease.as_deref() {
            Some(lease) => lease_active(c, lease, now)?,
            None => false,
        };
        let ledger = gc_ledger::find(c, LAUNCH_PROCESS, &identity)?;
        launches.push(Launch {
            group: group(&evidence),
            resource_id: id,
            resource_identity: identity,
            process,
            ownership_level: level,
            executable,
            file_identity: file,
            uid: u32::try_from(uid).map_err(|_| JobError::StorageFailure)?,
            source,
            session_key,
            owner_lease,
            closed_at_ms,
            other_leases,
            owner_lease_active,
            ledger,
        });
    }
    Ok(launches)
}

/// When the launched session's close was first recorded.
fn closed_at(c: &Connection, session_key: &str) -> JobResult<Option<u64>> {
    let at: Option<i64> = c
        .query_row(
            "SELECT min(created_at) FROM audit_events WHERE event_type=?1 AND entity_id=?2",
            params![SESSION_CLOSED, session_key],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    at.map(unsigned).transpose()
}

/// A child whose own session still holds its lease is not a candidate: the
/// session is running, so nothing has orphaned it. Such a child gets no
/// ledger row and no candidate count (like a managed-exec child whose owner
/// session is open), and the next pass reads it again.
impl Launch {
    pub(crate) fn owned_by_an_active_lease(&self) -> bool {
        self.owner_lease_active
    }
}

fn lease_active(c: &Connection, lease: &str, now: u64) -> JobResult<bool> {
    let active: i64 = c.query_row(
        "SELECT count(*) FROM resource_leases WHERE id=?1 AND state='ACTIVE'
         AND (expires_at IS NULL OR expires_at>?2)",
        params![lease, now as i64],
        |r| r.get(0),
    )?;
    unsigned(active).map(|count| count > 0)
}

fn other_leases(c: &Connection, resource: &str, owner: Option<&str>, now: u64) -> JobResult<u64> {
    let count: i64 = c.query_row(
        "SELECT count(*) FROM resource_leases WHERE resource_id=?1 AND state='ACTIVE'
         AND (expires_at IS NULL OR expires_at>?2) AND (?3 IS NULL OR id<>?3)",
        params![resource, now as i64, owner],
        |r| r.get(0),
    )?;
    unsigned(count)
}

/// End the owner session's own lease at the recorded close.
pub(crate) fn end_owner_lease(c: &Connection, lease: &str, closed_at_ms: u64) -> JobResult<()> {
    c.execute(
        "UPDATE resource_leases SET state='ENDED',expires_at=?2 WHERE id=?1 AND state='ACTIVE'",
        params![lease, closed_at_ms as i64],
    )?;
    Ok(())
}

/// Stop tracking a resource: `RECLAIMED` after a verified termination,
/// `RELEASED` when its process ended on its own.
pub(crate) fn settle(c: &Connection, resource_id: &str, state: &str) -> JobResult<()> {
    c.execute(
        "UPDATE resource_objects SET state=?2 WHERE id=?1 AND state IN ('TRACKED','TERMINATING')",
        params![resource_id, state],
    )?;
    Ok(())
}

/// One signal sent to an owned process or process group.
pub(crate) struct SignalRecord<'a> {
    pub ledger_id: &'a str,
    pub signal: &'a str,
    pub pid: u32,
    pub group: Option<u32>,
    pub scope: &'a str,
    pub at_ms: u64,
}

pub(crate) fn record_signal(c: &Connection, s: &SignalRecord<'_>) -> JobResult<()> {
    let payload = serde_json::json!({
        "kind": "process",
        "signal": s.signal,
        "pid": s.pid,
        "group": s.group,
        "scope": s.scope,
        "observed_at_ms": s.at_ms,
    });
    c.execute(
        "INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at)
         VALUES(lower(hex(randomblob(16))),'INFO',?1,?2,?3,?4)",
        params![SIGNAL_EVENT, s.ledger_id, payload.to_string(), s.at_ms as i64],
    )?;
    Ok(())
}

/// Whether the process kind's scope exists: a recorded process birth or a
/// process ledger row.
pub(crate) fn has_scope(c: &Connection) -> JobResult<bool> {
    Ok(c.query_row(
        concat!(
            "SELECT EXISTS(SELECT 1 FROM resource_births WHERE sweep_kind='process')
         OR EXISTS(SELECT 1 FROM gc_operations WHERE ",
            arc_storage::ledger_kind!(),
            "='process')"
        ),
        [],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_group_is_read_from_the_evidence_labels_only() {
        assert_eq!(group(r#"["launch_process_group","group:42"]"#), Some(42));
        assert_eq!(group(r#"["launch_process_group"]"#), None);
        assert_eq!(group("not json"), None);
    }
}
