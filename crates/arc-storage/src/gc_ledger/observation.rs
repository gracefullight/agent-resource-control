//! Discovery-time snapshots for the daemon's existing SQLite writer.
//!
//! Contract for the headless lane:
//! - A completed request-local, manual or scheduled discovery publishes one
//!   snapshot per scope. A skipped, incomplete or unavailable discovery
//!   keeps the previous snapshot. A complete discovery of zero candidates
//!   replaces it with an empty snapshot.
//! - In the same writer transaction as the candidate ledger changes, call
//!   `Scope::may_publish` before recording candidates. A paused, removed or
//!   replaced registration cannot publish. Root removal discards its
//!   snapshot in the root mutation transaction. A replacement starts
//!   unscanned even if its canonical path and filesystem identity match.
//! - Freeze the rows after protect or eligible, before starting any deletes.
//!   Later claims, deletes, protection and recovery never change a frozen
//!   member. In-flight, backing-off, exhausted and historical rows that this
//!   discovery did not refresh are excluded, as are Reaper rows.
//! - Store the projection in the writer's SQLite TEMP schema. It lives for
//!   the daemon process. A restart starts unscanned and does not rebuild the
//!   projection from the persisted ledger. Publish membership, figures and
//!   timestamp atomically. Read a bounded sorted prefix with exact totals.

use super::LedgerRow;
use crate::{
    jobs::{JobError, JobResult},
    project_roots::{self, Root},
};
use arc_ipc::sweep::{
    inventory::{display_text, ObservationState, DOCKER_SCOPE},
    GcState, SweepKind,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy)]
pub enum Scope<'a> {
    Project(&'a Root),
    Docker,
    /// The one scope of an owned kind (`worktree`, `browser`, `process`).
    Owned(SweepKind),
}

impl<'a> Scope<'a> {
    pub fn kind(self) -> SweepKind {
        match self {
            Self::Project(_) => SweepKind::Project,
            Self::Docker => SweepKind::Docker,
            Self::Owned(kind) => kind,
        }
    }

    pub fn id(self) -> &'a str {
        match self {
            Self::Project(root) => &root.id,
            Self::Docker => DOCKER_SCOPE,
            Self::Owned(kind) => arc_ipc::sweep::owned::scope_id(kind).unwrap_or(""),
        }
    }

    /// Verify the generation and active state on the writer before publishing.
    /// Call with the same transaction that writes the discovery and snapshot.
    pub fn may_publish(self, connection: &Connection) -> JobResult<bool> {
        match self {
            Self::Project(root) => project_roots::authorizes(
                connection,
                &root.canonical_path,
                root.device,
                root.inode,
                Some(self.id()),
            ),
            Self::Docker => Ok(true),
            Self::Owned(kind) => Ok(kind.is_owned()),
        }
    }
}

/// The connection-local projection; created on first use by the writer.
const SCHEMA: &str = "
CREATE TEMP TABLE IF NOT EXISTS sweep_observed_scopes(
    kind TEXT NOT NULL, scope_id TEXT NOT NULL, observed_at INTEGER,
    candidates INTEGER NOT NULL DEFAULT 0, protected INTEGER NOT NULL DEFAULT 0,
    estimated_bytes INTEGER NOT NULL DEFAULT 0, attempt_state TEXT, attempt_reason TEXT,
    PRIMARY KEY(kind, scope_id)) WITHOUT ROWID;
CREATE TEMP TABLE IF NOT EXISTS sweep_observed_members(
    kind TEXT NOT NULL, scope_id TEXT NOT NULL, ledger_id TEXT NOT NULL,
    resource_type TEXT NOT NULL, catalogue_class TEXT NOT NULL, masked_path TEXT NOT NULL,
    state TEXT NOT NULL, protection_reason TEXT, last_activity_at INTEGER,
    estimated INTEGER NOT NULL, estimated_bytes INTEGER,
    PRIMARY KEY(kind, scope_id, ledger_id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS temp.sweep_observed_members_order
    ON sweep_observed_members(kind, scope_id, masked_path, resource_type, ledger_id);";

fn ensure(connection: &Connection) -> JobResult<()> {
    connection.execute_batch(SCHEMA)?;
    Ok(())
}

fn signed(value: u64) -> JobResult<i64> {
    i64::try_from(value).map_err(|_| JobError::InvalidRequest)
}

fn unsigned(value: i64) -> JobResult<u64> {
    u64::try_from(value).map_err(|_| JobError::StorageFailure)
}

/// One member of an observation, frozen when discovery recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub ledger_id: String,
    pub resource_type: String,
    pub catalogue_class: String,
    /// The bounded masked path ([`display_text`]).
    pub masked_path: String,
    /// DISCOVERED (with a protection reason) or ELIGIBLE.
    pub state: GcState,
    pub protection_reason: Option<String>,
    pub last_activity_at_ms: Option<u64>,
    pub estimated: bool,
    pub estimated_bytes: Option<u64>,
}

impl Member {
    /// Freeze a row this discovery just recorded: protected (DISCOVERED with
    /// a reason) or ELIGIBLE. Any other row is not a member.
    pub fn frozen(row: &LedgerRow) -> Option<Self> {
        let member = matches!(
            (row.state, &row.protection_reason),
            (GcState::Discovered, Some(_)) | (GcState::Eligible, None)
        );
        member.then(|| Self {
            ledger_id: row.id.clone(),
            resource_type: row.resource_type.clone(),
            catalogue_class: row.catalogue_class.clone(),
            masked_path: display_text(&row.masked_path),
            state: row.state,
            protection_reason: row.protection_reason.clone(),
            last_activity_at_ms: row.last_activity_at_ms,
            estimated: row.estimated,
            estimated_bytes: row.estimated_bytes,
        })
    }
}

/// Replace the observation of `scope` with exactly `members` (repeats of
/// one ledger row count once), published at `observed_at_ms`. Returns
/// `false`, writing nothing, when the scope may not publish. Call inside the
/// transaction that recorded the members.
pub fn publish(
    connection: &Connection,
    scope: Scope,
    members: &[Member],
    observed_at_ms: u64,
) -> JobResult<bool> {
    if !scope.may_publish(connection)? {
        return Ok(false);
    }
    ensure(connection)?;
    let (kind, id) = (scope.kind().as_str(), scope.id());
    connection.execute(
        "DELETE FROM sweep_observed_members WHERE kind=?1 AND scope_id=?2",
        params![kind, id],
    )?;
    let mut insert = connection.prepare_cached(
        "INSERT INTO sweep_observed_members(kind,scope_id,ledger_id,resource_type,
         catalogue_class,masked_path,state,protection_reason,last_activity_at,estimated,
         estimated_bytes) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
         ON CONFLICT(kind,scope_id,ledger_id) DO NOTHING",
    )?;
    for m in members {
        insert.execute(params![
            kind,
            id,
            m.ledger_id,
            m.resource_type,
            m.catalogue_class,
            m.masked_path,
            m.state.as_str(),
            m.protection_reason,
            m.last_activity_at_ms.map(signed).transpose()?,
            m.estimated,
            m.estimated_bytes.map(signed).transpose()?,
        ])?;
    }
    connection.execute(
        "INSERT INTO sweep_observed_scopes(kind,scope_id,observed_at,candidates,protected,
         estimated_bytes) SELECT ?1,?2,?3,count(*),count(protection_reason),
         coalesce(sum(estimated_bytes),0) FROM sweep_observed_members WHERE kind=?1 AND scope_id=?2
         ON CONFLICT(kind,scope_id) DO UPDATE SET observed_at=excluded.observed_at,
         candidates=excluded.candidates,protected=excluded.protected,
         estimated_bytes=excluded.estimated_bytes,attempt_state=NULL,attempt_reason=NULL",
        params![kind, id, signed(observed_at_ms)?],
    )?;
    Ok(true)
}

/// Record a skipped or unavailable attempt; the observation is retained.
pub fn attempt(
    connection: &Connection,
    kind: SweepKind,
    scope_id: &str,
    state: ObservationState,
    reason: &str,
) -> JobResult<()> {
    let state = match state {
        ObservationState::Skipped => "skipped",
        ObservationState::Unavailable => "unavailable",
        _ => return Err(JobError::InvalidRequest),
    };
    ensure(connection)?;
    connection.execute(
        "INSERT INTO sweep_observed_scopes(kind,scope_id,attempt_state,attempt_reason)
         VALUES(?1,?2,?3,?4) ON CONFLICT(kind,scope_id) DO UPDATE SET
         attempt_state=excluded.attempt_state,attempt_reason=excluded.attempt_reason",
        params![kind.as_str(), scope_id, state, reason],
    )?;
    Ok(())
}

/// Forget a scope's observation (a removed root).
pub fn discard(connection: &Connection, kind: SweepKind, scope_id: &str) -> JobResult<()> {
    ensure(connection)?;
    for table in ["sweep_observed_members", "sweep_observed_scopes"] {
        connection.execute(
            &format!("DELETE FROM {table} WHERE kind=?1 AND scope_id=?2"),
            params![kind.as_str(), scope_id],
        )?;
    }
    Ok(())
}

/// A scope's retained observation and its latest unfinished attempt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stored {
    pub observed_at_ms: Option<u64>,
    pub candidates: u64,
    pub protected: u64,
    pub estimated_bytes: u64,
    /// `Skipped` or `Unavailable` with its reason, newer than the observation.
    pub attempt: Option<(ObservationState, String)>,
}

/// The stored state of one scope; `None` when never observed or attempted.
pub fn stored(
    connection: &Connection,
    kind: SweepKind,
    scope_id: &str,
) -> JobResult<Option<Stored>> {
    ensure(connection)?;
    let raw = connection
        .query_row(
            "SELECT observed_at,candidates,protected,estimated_bytes,attempt_state,attempt_reason
             FROM sweep_observed_scopes WHERE kind=?1 AND scope_id=?2",
            params![kind.as_str(), scope_id],
            |r| {
                Ok((
                    r.get::<_, Option<i64>>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((at, candidates, protected, bytes, state, reason)) = raw else {
        return Ok(None);
    };
    let attempt = match (state.as_deref(), reason) {
        (None, _) => None,
        (Some("skipped"), Some(reason)) => Some((ObservationState::Skipped, reason)),
        (Some("unavailable"), Some(reason)) => Some((ObservationState::Unavailable, reason)),
        _ => return Err(JobError::StorageFailure),
    };
    Ok(Some(Stored {
        observed_at_ms: at.map(unsigned).transpose()?,
        candidates: unsigned(candidates)?,
        protected: unsigned(protected)?,
        estimated_bytes: unsigned(bytes)?,
        attempt,
    }))
}

/// Up to `limit` members of the given scopes, ordered by kind, scope ID,
/// masked path, resource type and ledger ID. Returns `(kind, scope_id, member)`.
pub fn members(
    connection: &Connection,
    scopes: &HashSet<(SweepKind, String)>,
    limit: usize,
) -> JobResult<Vec<(SweepKind, String, Member)>> {
    ensure(connection)?;
    let mut statement = connection.prepare(
        "SELECT kind,scope_id,ledger_id,resource_type,catalogue_class,masked_path,state,
         protection_reason,last_activity_at,estimated,estimated_bytes FROM sweep_observed_members
         ORDER BY kind,scope_id,masked_path,resource_type,ledger_id",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while found.len() < limit {
        let Some(r) = rows.next()? else { break };
        let kind = SweepKind::parse(&r.get::<_, String>(0)?).ok_or(JobError::StorageFailure)?;
        let scope_id: String = r.get(1)?;
        if !scopes.contains(&(kind, scope_id.clone())) {
            continue;
        }
        let member = Member {
            ledger_id: r.get(2)?,
            resource_type: r.get(3)?,
            catalogue_class: r.get(4)?,
            masked_path: r.get(5)?,
            state: GcState::parse(&r.get::<_, String>(6)?).ok_or(JobError::StorageFailure)?,
            protection_reason: r.get(7)?,
            last_activity_at_ms: r.get::<_, Option<i64>>(8)?.map(unsigned).transpose()?,
            estimated: r.get(9)?,
            estimated_bytes: r.get::<_, Option<i64>>(10)?.map(unsigned).transpose()?,
        };
        found.push((kind, scope_id, member));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migration::{self, MIGRATIONS};

    #[test]
    fn replaced_root_cannot_publish_to_its_successor_even_at_the_same_path() {
        let mut db = Connection::open_in_memory().unwrap();
        migration::migrate(&mut db, MIGRATIONS).unwrap();
        let path = "/fixture/path";
        project_roots::add(&mut db, path, 1, 2, 1).unwrap();
        let previous = project_roots::list(&db).unwrap().remove(0);
        assert!(Scope::Project(&previous).may_publish(&db).unwrap());
        assert!(project_roots::remove(&mut db, path, 2).unwrap());
        project_roots::add(&mut db, path, 1, 2, 3).unwrap();
        let current = project_roots::list(&db).unwrap().remove(0);
        assert_ne!(
            Scope::Project(&previous).id(),
            Scope::Project(&current).id()
        );
        assert!(!Scope::Project(&previous).may_publish(&db).unwrap());
        assert!(Scope::Project(&current).may_publish(&db).unwrap());
        project_roots::set_state(&db, path, project_roots::RootState::Paused, 4).unwrap();
        assert!(!Scope::Project(&current).may_publish(&db).unwrap());
        assert_eq!(Scope::Docker.id(), DOCKER_SCOPE);
        assert!(Scope::Docker.may_publish(&db).unwrap());
    }

    fn member(id: &str, path: &str, protection: Option<&str>, bytes: u64) -> Member {
        Member {
            ledger_id: id.into(),
            resource_type: "project_build_output".into(),
            catalogue_class: "build_output".into(),
            masked_path: path.into(),
            state: if protection.is_some() {
                GcState::Discovered
            } else {
                GcState::Eligible
            },
            protection_reason: protection.map(Into::into),
            last_activity_at_ms: Some(1),
            estimated: false,
            estimated_bytes: Some(bytes),
        }
    }

    /// One published observation is the exact membership: a republish
    /// replaces it, an attempt keeps it, removal discards it, and a read
    /// returns a bounded sorted prefix of the requested scopes only.
    #[test]
    fn publish_replaces_attempt_retains_and_removal_discards_the_observation() {
        let mut db = Connection::open_in_memory().unwrap();
        migration::migrate(&mut db, MIGRATIONS).unwrap();
        let path = "/fixture/root";
        project_roots::add(&mut db, path, 1, 2, 1).unwrap();
        let root = project_roots::list(&db).unwrap().remove(0);
        let scope = Scope::Project(&root);
        assert_eq!(stored(&db, SweepKind::Project, &root.id).unwrap(), None);
        let first = [
            member("b", "~/w/b/target", None, 10),
            member("a", "~/w/a/target", Some("recently modified"), 5),
            member("a", "~/w/a/target", Some("recently modified"), 5),
        ];
        assert!(publish(&db, scope, &first, 100).unwrap());
        assert!(publish(
            &db,
            Scope::Docker,
            &[member("d", "build cache", None, 0)],
            90
        )
        .unwrap());
        let figures = stored(&db, SweepKind::Project, &root.id).unwrap().unwrap();
        assert_eq!(
            (
                figures.observed_at_ms,
                figures.candidates,
                figures.protected
            ),
            (Some(100), 2, 1)
        );
        assert_eq!((figures.estimated_bytes, figures.attempt), (15, None));
        let all: HashSet<_> = [
            (SweepKind::Project, root.id.clone()),
            (SweepKind::Docker, DOCKER_SCOPE.to_owned()),
        ]
        .into();
        let listed = members(&db, &all, 10).unwrap();
        let order: Vec<_> = listed
            .iter()
            .map(|(_, _, m)| m.ledger_id.as_str())
            .collect();
        assert_eq!(order, ["d", "a", "b"]);
        let only: HashSet<_> = [(SweepKind::Project, root.id.clone())].into();
        assert_eq!(members(&db, &only, 1).unwrap()[0].2.ledger_id, "a");

        attempt(
            &db,
            SweepKind::Project,
            &root.id,
            ObservationState::Skipped,
            "governor off",
        )
        .unwrap();
        let retained = stored(&db, SweepKind::Project, &root.id).unwrap().unwrap();
        assert_eq!(retained.candidates, 2);
        assert_eq!(
            retained.attempt,
            Some((ObservationState::Skipped, "governor off".into()))
        );
        assert!(publish(&db, scope, &[], 200).unwrap());
        let empty = stored(&db, SweepKind::Project, &root.id).unwrap().unwrap();
        assert_eq!(
            (empty.observed_at_ms, empty.candidates, empty.attempt),
            (Some(200), 0, None)
        );
        assert!(members(&db, &only, 10).unwrap().is_empty());

        project_roots::set_state(&db, path, project_roots::RootState::Paused, 3).unwrap();
        assert!(!publish(&db, scope, &first, 300).unwrap());
        assert_eq!(
            stored(&db, SweepKind::Project, &root.id)
                .unwrap()
                .unwrap()
                .observed_at_ms,
            Some(200)
        );
        assert!(project_roots::remove(&mut db, path, 4).unwrap());
        assert_eq!(stored(&db, SweepKind::Project, &root.id).unwrap(), None);
        assert_eq!(members(&db, &all, 10).unwrap().len(), 1);
    }
}
