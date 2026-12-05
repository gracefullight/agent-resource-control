//! Writer reads of the browser kind (SRS 12.7, 12.4): the agent profiles
//! from their managed births (`resource_births`, `resource_objects`), the
//! session artifacts born by the same jobs, every ACTIVE lease with the
//! running jobs of its holder, and the running managed children with their
//! Reaper-registered owner session. Process liveness is probed later, off
//! the writer ([`super::facts`]).
use crate::sweep::project::identity::Node;
use arc_core::process_identity::ProcessIdentity;
use arc_ipc::jobs::JobId;
use arc_storage::jobs::{JobError, JobResult};
use rusqlite::{params, Connection, OptionalExtension};

/// `resource_objects.resource_type` values written by the CLI recognizer.
pub(super) const PROFILE: &str = "browser_profile";
pub(super) const ARTIFACTS: &str = "browser_artifacts";
/// A personal root found under `HOME` (inventory only; never agent-owned).
pub(super) const PERSONAL: &str = "personal_browser_profile";
pub(super) const EVIDENCE_CREATED: &str = "created by command";
/// Profiles considered in one pass.
const MAX_PROFILES: i64 = 256;
const MAX_RUNNING: i64 = 1024;

/// One lease holder: a session key or a job id, with the wrappers of its
/// running jobs and the launching sessions its births recorded (`None`: a
/// session that could not be read, treated as live).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Holder {
    pub(super) key: String,
    pub(super) running: Vec<ProcessIdentity>,
    pub(super) sessions: Vec<Option<ProcessIdentity>>,
}
impl Holder {
    /// A running job with a live wrapper, or a live launching session.
    pub(super) fn active(&self) -> bool {
        self.running.iter().any(super::facts::live)
            || self
                .sessions
                .iter()
                .any(|session| session.as_ref().is_none_or(super::facts::live))
    }
}

/// The `session <pid> <start> <boot>` evidence label of a birth: `None` for
/// no label or `session none`, `Some(None)` for an unreadable session.
fn session_label(evidence: &[String]) -> Option<Option<ProcessIdentity>> {
    let label = evidence.iter().find_map(|e| e.strip_prefix("session "))?;
    let mut words = label.split(' ');
    match (words.next(), words.next(), words.next()) {
        (Some("none"), None, None) => None,
        (Some(pid), Some(start), Some(boot)) => Some(
            pid.parse::<i64>()
                .ok()
                .and_then(|pid| identity(pid, start.into(), boot.into()).ok()),
        ),
        _ => Some(None),
    }
}

/// The launching sessions of the births whose lease holder is `key`.
fn sessions_of(
    connection: &Connection,
    resource_id: &str,
    key: &str,
) -> JobResult<Vec<Option<ProcessIdentity>>> {
    let mut statement = connection.prepare(
        "SELECT evidence_json FROM resource_births WHERE resource_id=?1
         AND COALESCE(session_key,job_id)=?2",
    )?;
    let rows = statement.query_map(params![resource_id, key], |r| r.get::<_, String>(0))?;
    let mut sessions = Vec::new();
    for row in rows {
        let evidence: Vec<String> = serde_json::from_str(&row?).unwrap_or_default();
        sessions.extend(session_label(&evidence));
    }
    Ok(sessions)
}

/// One agent-owned profile candidate from its births.
#[derive(Debug, Clone)]
pub(super) struct Profile {
    pub(super) resource_identity: String,
    pub(super) node: Node,
    pub(super) level: String,
    /// Some birth of this very directory was created by its command.
    pub(super) created: bool,
    pub(super) artifacts: Vec<Node>,
    /// The holders of the ACTIVE leases.
    pub(super) holders: Vec<Holder>,
    /// Every owner session's birth lease, released ones included (SWP-024):
    /// more than one makes a live holder a `shared lease`.
    pub(super) owners: usize,
}

impl Profile {
    /// A command created this very directory and every merged owner's
    /// birth is PROVEN or ATTESTED (a weaker merged level is never deleted).
    pub(super) fn agent_owned(&self) -> bool {
        use arc_ipc::sweep::birth::{LEVEL_ATTESTED, LEVEL_PROVEN};
        self.created && [LEVEL_PROVEN, LEVEL_ATTESTED].contains(&self.level.as_str())
    }
}

/// A running managed child and its Reaper-registered owner session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RunningJob {
    pub(super) job_id: JobId,
    pub(super) observer: ProcessIdentity,
    pub(super) child: ProcessIdentity,
    pub(super) session: Option<ProcessIdentity>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Snapshot {
    pub(super) profiles: Vec<Profile>,
    pub(super) running: Vec<RunningJob>,
}

fn identity(pid: i64, start: String, boot: String) -> JobResult<ProcessIdentity> {
    let identity = ProcessIdentity {
        pid: u32::try_from(pid).map_err(|_| JobError::StorageFailure)?,
        start_token: start,
        boot_id: boot,
    };
    identity
        .is_valid()
        .then_some(identity)
        .ok_or(JobError::StorageFailure)
}

fn evidence_created(connection: &Connection, resource_id: &str) -> JobResult<bool> {
    let mut statement = connection.prepare(
        "SELECT evidence_json FROM resource_births WHERE resource_id=?1 AND sweep_kind='browser'
         AND ownership_level='PROVEN'",
    )?;
    let rows = statement.query_map([resource_id], |r| r.get::<_, String>(0))?;
    for row in rows {
        let evidence: Vec<String> = serde_json::from_str(&row?).unwrap_or_default();
        if evidence.iter().any(|e| e == EVIDENCE_CREATED) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The observers of the running jobs of one holder key.
pub(super) fn running_of(connection: &Connection, key: &str) -> JobResult<Vec<ProcessIdentity>> {
    let by_session = key.len() == 64;
    let sql = if by_session {
        "SELECT l.observer_pid,l.observer_start_token,l.observer_boot_id FROM jobs j
         JOIN job_lifecycle l ON l.job_id=j.id WHERE j.session_key=?1 AND l.outcome_kind IS NULL
         LIMIT 64"
    } else {
        "SELECT observer_pid,observer_start_token,observer_boot_id FROM job_lifecycle
         WHERE job_id=?1 AND outcome_kind IS NULL"
    };
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map([key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    rows.map(|row| {
        let (pid, start, boot) = row?;
        identity(pid, start, boot)
    })
    .collect()
}

/// One lease holder of `resource_id` with its recorded identities.
pub(super) fn holder(connection: &Connection, resource_id: &str, key: &str) -> JobResult<Holder> {
    Ok(Holder {
        key: key.to_owned(),
        running: running_of(connection, key)?,
        sessions: sessions_of(connection, resource_id, key)?,
    })
}

fn holders(connection: &Connection, resource_id: &str) -> JobResult<Vec<Holder>> {
    let mut statement = connection.prepare(
        "SELECT DISTINCT process_identity FROM resource_leases WHERE resource_id=?1
         AND state='ACTIVE' AND process_identity IS NOT NULL ORDER BY process_identity",
    )?;
    let keys: Vec<String> = statement
        .query_map([resource_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    keys.into_iter()
        .map(|key| holder(connection, resource_id, &key))
        .collect()
}

/// The session artifacts born by the same jobs as `resource_id`.
fn artifacts(connection: &Connection, resource_id: &str) -> JobResult<Vec<Node>> {
    let mut statement = connection.prepare(
        "SELECT DISTINCT r.canonical_path,r.canonical_file_identity FROM resource_births a
         JOIN resource_births p ON p.job_id=a.job_id AND p.resource_id=?1
         JOIN resource_objects r ON r.id=a.resource_id
         WHERE a.sweep_kind='browser' AND r.resource_type=?2 AND r.canonical_path IS NOT NULL
         AND r.canonical_file_identity IS NOT NULL ORDER BY r.canonical_path",
    )?;
    let rows = statement.query_map(params![resource_id, ARTIFACTS], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut nodes = Vec::new();
    for row in rows {
        let (path, file) = row?;
        nodes.extend(super::facts::node(&path, &file));
    }
    Ok(nodes)
}

/// The profile of one resource identity, if it is a recorded agent profile.
pub(super) fn profile(
    connection: &Connection,
    resource_identity: &str,
) -> JobResult<Option<Profile>> {
    let row: Option<(String, String, String, String)> = connection
        .query_row(
            "SELECT id,canonical_path,canonical_file_identity,ownership_level FROM resource_objects
             WHERE resource_type=?1 AND resource_identity=?2 AND canonical_path IS NOT NULL
             AND canonical_file_identity IS NOT NULL",
            params![PROFILE, resource_identity],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((id, path, file, level)) = row else {
        return Ok(None);
    };
    let Some(node) = super::facts::node(&path, &file) else {
        return Ok(None);
    };
    Ok(Some(Profile {
        resource_identity: resource_identity.to_owned(),
        node,
        level,
        created: evidence_created(connection, &id)?,
        artifacts: artifacts(connection, &id)?,
        holders: holders(connection, &id)?,
        owners: arc_storage::leases::owners(connection, &id)?.len(),
    }))
}

/// Every running managed child, with its owner session when registered.
pub(super) fn running(connection: &Connection) -> JobResult<Vec<RunningJob>> {
    let mut statement = connection.prepare(
        "SELECT l.job_id,l.observer_pid,l.observer_start_token,l.observer_boot_id,l.child_pid,
         l.child_start_token,l.child_boot_id,r.owner_session_id FROM job_lifecycle l
         LEFT JOIN resource_objects r ON r.resource_type=?1 AND r.resource_identity=l.job_id
         AND r.ownership_level='PROVEN'
         WHERE l.outcome_kind IS NULL AND l.child_pid IS NOT NULL
         ORDER BY l.registered_at_ms DESC LIMIT ?2",
    )?;
    let rows = statement.query_map(
        params![arc_storage::reaper::RESOURCE_TYPE, MAX_RUNNING],
        |r| {
            Ok((
                (r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?),
                (
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get::<_, Option<String>>(7)?,
                ),
            ))
        },
    )?;
    rows.map(|row| {
        let ((job, opid, ostart, oboot), (cpid, cstart, cboot, session)) = row?;
        Ok(RunningJob {
            job_id: JobId::try_from(job).map_err(|_| JobError::StorageFailure)?,
            observer: identity(opid, ostart, oboot)?,
            child: identity(cpid, cstart, cboot)?,
            session: session.and_then(|text| serde_json::from_str(&text).ok()),
        })
    })
    .collect()
}

/// The pass input: recorded agent profiles (oldest birth first) and the
/// running managed children.
pub(super) fn snapshot(connection: &Connection) -> JobResult<Snapshot> {
    let mut statement = connection.prepare(
        "SELECT r.resource_identity FROM resource_objects r WHERE r.resource_type=?1
         AND EXISTS(SELECT 1 FROM resource_births b WHERE b.resource_id=r.id AND b.sweep_kind='browser')
         ORDER BY r.created_at,r.id LIMIT ?2",
    )?;
    let identities: Vec<String> = statement
        .query_map(params![PROFILE, MAX_PROFILES], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut profiles = Vec::with_capacity(identities.len());
    for identity in identities {
        profiles.extend(profile(connection, &identity)?);
    }
    Ok(Snapshot {
        profiles,
        running: running(connection)?,
    })
}

/// Whether the kind has a scope: a recorded agent profile birth.
pub(super) fn has_births(connection: &Connection) -> JobResult<bool> {
    Ok(connection
        .query_row(
            "SELECT 1 FROM resource_births WHERE sweep_kind='browser' LIMIT 1",
            [],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// MET-012: allocated bytes of the agent-owned profiles still present as of
/// the latest pass (personal roots, unverified reused directories and
/// artifacts excluded).
pub(super) fn footprint(connection: &Connection) -> JobResult<u64> {
    let total: i64 = connection.query_row(
        concat!(
            "SELECT COALESCE(SUM(g.estimated_bytes),0) FROM gc_operations g
         JOIN resource_objects r ON r.id=g.resource_id WHERE ",
            arc_storage::ledger_kind!("g"),
            "='browser'
         AND r.resource_type=?1 AND g.catalogue_class=?2 AND g.state<>'VERIFIED'"
        ),
        params![PROFILE, super::pass::AGENT_CLASS],
        |r| r.get(0),
    )?;
    u64::try_from(total).map_err(|_| JobError::StorageFailure)
}

/// MET-022: dedicated profiles removed and verified (one audit row each).
pub(super) fn removed(connection: &Connection) -> JobResult<u64> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM audit_events WHERE event_type='gc.delete.completed'
         AND json_extract(payload_redacted_json,'$.kind')='browser'
         AND json_extract(payload_redacted_json,'$.resource_type')=?1",
        [PROFILE],
        |r| r.get(0),
    )?;
    u64::try_from(count).map_err(|_| JobError::StorageFailure)
}

/// Browser rows a crash left CLAIMED or REVALIDATED; only read under the
/// kind's pass lock, where no claim of this daemon is outstanding.
pub(super) fn stranded(connection: &Connection) -> JobResult<Vec<String>> {
    let mut statement = connection.prepare(concat!(
        "SELECT id FROM gc_operations WHERE ",
        arc_storage::ledger_kind!(),
        "='browser'
         AND state IN ('CLAIMED','REVALIDATED') ORDER BY updated_at,id"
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
    fn a_session_label_is_an_identity_none_or_unreadable() {
        let boot = "01234567-89ab-cdef-0123-456789abcdef";
        let label = |text: &str| vec!["managed exec".to_owned(), text.to_owned()];
        let read = session_label(&label(&format!("session 42 1700000000000000 {boot}")));
        assert_eq!(read.flatten().map(|id| id.pid), Some(42));
        assert_eq!(session_label(&label("session none")), None);
        assert_eq!(session_label(&label("session unknown")), Some(None));
        assert_eq!(session_label(&label("session 0 1 x")), Some(None));
        assert_eq!(session_label(&["created by command".to_owned()]), None);
        // An unreadable session is live: the lease stays active.
        let holder = Holder {
            key: "a".repeat(32),
            running: Vec::new(),
            sessions: vec![None],
        };
        assert!(holder.active());
        let ended = Holder {
            sessions: Vec::new(),
            ..holder
        };
        assert!(!ended.active());
    }
}
