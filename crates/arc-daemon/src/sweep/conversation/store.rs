//! Writer reads of the conversation kind (SRS 12.8, 12.4): the hook-observed
//! records from their `conversation` births (`resource_births_gc`,
//! `resource_objects`), the vendor, session digest and launching processes
//! those births recorded, and the running managed jobs of each session.
//! Process liveness and the files themselves are read later, off the writer
//! ([`super::facts`]). Nothing here reads or stores conversation text.
use crate::sweep::project::identity::Node;
use arc_core::process_identity::ProcessIdentity;
use arc_storage::jobs::{JobError, JobResult};
use rusqlite::{params, Connection, OptionalExtension};

/// `resource_objects.resource_type` written by the CLI recognizer.
pub(super) const RECORD: &str = "conversation_record";
/// The evidence label the CLI recognizer writes on the hook route only.
const HOOK_EVIDENCE: &str = "hook transcript_path";
/// Records considered in one pass.
const MAX_RECORDS: i64 = 256;

/// One hook-observed conversation record and what its births recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record {
    pub(super) resource_id: String,
    pub(super) resource_identity: String,
    pub(super) node: Node,
    /// `resource_objects.ownership_level` (`PROVEN` from a managed birth).
    pub(super) level: String,
    /// Every birth came through the installed hook route with a vendor and
    /// a session: the PROVEN observation of SRS 12.8.
    pub(super) hooked: bool,
    /// The one vendor all births name; `None` when absent or conflicting.
    pub(super) vendor: Option<String>,
    /// The session digest of the latest birth.
    pub(super) session_key: Option<String>,
    /// The latest hook observation.
    pub(super) observed_at_ms: u64,
    /// Launching shells and agent processes (`None`: unreadable, so live).
    pub(super) processes: Vec<Option<ProcessIdentity>>,
    /// Wrappers of the session's running managed jobs.
    pub(super) running: Vec<ProcessIdentity>,
}

fn identity(pid: i64, start: String, boot: String) -> Option<ProcessIdentity> {
    let identity = ProcessIdentity {
        pid: u32::try_from(pid).ok()?,
        start_token: start,
        boot_id: boot,
    };
    identity.is_valid().then_some(identity)
}

/// A `session|agent <pid> <start> <boot>` label: `None` for no label or
/// `none`, `Some(None)` for an unreadable process.
pub(super) fn process_label(evidence: &str) -> Option<Option<ProcessIdentity>> {
    let label = evidence
        .strip_prefix("session ")
        .or_else(|| evidence.strip_prefix("agent "))?;
    let mut words = label.split(' ');
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some("none"), None, None, None) => None,
        (Some(pid), Some(start), Some(boot), None) => Some(
            pid.parse::<i64>()
                .ok()
                .and_then(|pid| identity(pid, start.into(), boot.into())),
        ),
        _ => Some(None),
    }
}

pub(super) fn node(path: &str, file: &str) -> Option<Node> {
    let (device, inode) = file.split_once(':')?;
    Some(Node {
        path: path.to_owned(),
        device: device.parse().ok()?,
        inode: inode.parse().ok()?,
    })
}

/// The observers of the running managed jobs of one session digest.
fn running(connection: &Connection, session_key: &str) -> JobResult<Vec<ProcessIdentity>> {
    let mut statement = connection.prepare(
        "SELECT l.observer_pid,l.observer_start_token,l.observer_boot_id FROM jobs j
         JOIN job_lifecycle l ON l.job_id=j.id WHERE j.session_key=?1 AND l.outcome_kind IS NULL
         LIMIT 64",
    )?;
    let rows = statement.query_map([session_key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let mut found = Vec::new();
    for row in rows {
        let (pid, start, boot) = row?;
        found.extend(identity(pid, start, boot));
    }
    Ok(found)
}

/// The record of one resource id, if it is a hook-observed record.
pub(super) fn record(connection: &Connection, resource_id: &str) -> JobResult<Option<Record>> {
    let row: Option<(String, String, String, String)> = connection
        .query_row(
            "SELECT resource_identity,canonical_path,canonical_file_identity,ownership_level
             FROM resource_objects WHERE id=?1 AND resource_type=?2
             AND canonical_path IS NOT NULL AND canonical_file_identity IS NOT NULL",
            params![resource_id, RECORD],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((resource_identity, path, file, level)) = row else {
        return Ok(None);
    };
    let Some(node) = node(&path, &file) else {
        return Ok(None);
    };
    let mut statement = connection.prepare(
        "SELECT session_key,evidence_json,observed_at FROM resource_births_gc
         WHERE resource_id=?1 AND sweep_kind='conversation' ORDER BY observed_at,rowid",
    )?;
    let births = statement
        .query_map([resource_id], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if births.is_empty() {
        return Ok(None);
    }
    let mut record = Record {
        resource_id: resource_id.to_owned(),
        resource_identity,
        node,
        level,
        hooked: true,
        vendor: None,
        session_key: None,
        observed_at_ms: 0,
        processes: Vec::new(),
        running: Vec::new(),
    };
    let mut vendors = Vec::new();
    for (session, evidence, observed) in births {
        let evidence: Vec<String> = serde_json::from_str(&evidence).unwrap_or_default();
        let vendor = evidence.iter().find_map(|e| e.strip_prefix("vendor "));
        record.hooked &=
            session.is_some() && vendor.is_some() && evidence.iter().any(|e| e == HOOK_EVIDENCE);
        vendors.extend(vendor.map(str::to_owned));
        record
            .processes
            .extend(evidence.iter().filter_map(|e| process_label(e)));
        if session.is_some() {
            record.session_key = session;
        }
        let observed = u64::try_from(observed).map_err(|_| JobError::StorageFailure)?;
        record.observed_at_ms = record.observed_at_ms.max(observed);
    }
    vendors.dedup();
    record.vendor = (vendors.len() == 1).then(|| vendors.remove(0));
    let mut keys: Vec<String> = connection
        .prepare(
            "SELECT DISTINCT session_key FROM resource_births_gc WHERE resource_id=?1
             AND session_key IS NOT NULL",
        )?
        .query_map([resource_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    keys.sort();
    for key in keys {
        record.running.extend(running(connection, &key)?);
    }
    Ok(Some(record))
}

/// The pass input: recorded conversation records, oldest first.
pub(super) fn snapshot(connection: &Connection) -> JobResult<Vec<Record>> {
    let mut statement = connection.prepare(
        "SELECT r.id FROM resource_objects r WHERE r.resource_type=?1
         AND EXISTS(SELECT 1 FROM resource_births_gc b WHERE b.resource_id=r.id
         AND b.sweep_kind='conversation') ORDER BY r.created_at,r.id LIMIT ?2",
    )?;
    let ids: Vec<String> = statement
        .query_map(params![RECORD, MAX_RECORDS], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut records = Vec::with_capacity(ids.len());
    for id in ids {
        records.extend(record(connection, &id)?);
    }
    Ok(records)
}

/// The resource id of one ledger row's resource.
pub(super) fn resource_of(connection: &Connection, ledger_id: &str) -> JobResult<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT resource_id FROM gc_operations WHERE id=?1",
            [ledger_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// Whether the kind has a scope: a recorded conversation birth.
pub(super) fn has_births(connection: &Connection) -> JobResult<bool> {
    Ok(connection
        .query_row(
            "SELECT 1 FROM resource_births_gc WHERE sweep_kind='conversation' LIMIT 1",
            [],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// MET-023: local chat records deleted and verified (one audit row each).
pub(super) fn removed(connection: &Connection) -> JobResult<u64> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM audit_events WHERE event_type='gc.delete.completed'
         AND json_extract(payload_redacted_json,'$.kind')='conversation'
         AND json_extract(payload_redacted_json,'$.resource_type')=?1",
        [RECORD],
        |r| r.get(0),
    )?;
    u64::try_from(count).map_err(|_| JobError::StorageFailure)
}

/// Conversation rows a crash left CLAIMED or REVALIDATED; read only under
/// the kind's pass lock, where no claim of this daemon is outstanding.
pub(super) fn stranded(connection: &Connection) -> JobResult<Vec<String>> {
    let mut statement = connection.prepare(concat!(
        "SELECT id FROM gc_operations WHERE ",
        arc_storage::ledger_kind!(),
        "='conversation' AND state IN ('CLAIMED','REVALIDATED') ORDER BY updated_at,id"
    ))?;
    let ids = statement
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_label_is_an_identity_none_or_unreadable() {
        let boot = "01234567-89ab-cdef-0123-456789abcdef";
        let read = process_label(&format!("agent 42 1700000000000000 {boot}"));
        assert_eq!(read.flatten().map(|id| id.pid), Some(42));
        assert_eq!(process_label("session none"), None);
        assert_eq!(process_label("agent unknown"), Some(None));
        assert_eq!(process_label("session 0 1 x"), Some(None));
        assert_eq!(process_label("vendor claude-code"), None);
        assert_eq!(
            node("/h/s.jsonl", "1:2"),
            Some(Node {
                path: "/h/s.jsonl".into(),
                device: 1,
                inode: 2
            })
        );
        assert_eq!(node("/h/s.jsonl", "x"), None);
    }
}
