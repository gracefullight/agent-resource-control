//! User-registered project roots (SRS 12.14, SWP-026; table `project_roots`
//! from migration 0015). Wave 1 (contract) delivers the read used by the
//! zero-roots safety rule; Lane A owns this file from wave 2 and adds the
//! add/remove/pause/resume writes, each of which keeps
//! `sweeper.project_roots` equal to "at least one root registered" through
//! `crate::sweep_switch::set_derived` in the same transaction.
use crate::jobs::{JobError, JobResult};
use rusqlite::Connection;

mod figures;
pub use figures::{root_figures, Figures};

/// The registration state of one root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootState {
    Active,
    Paused,
}
impl RootState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Paused => "PAUSED",
        }
    }
    fn parse(value: &str) -> JobResult<Self> {
        match value {
            "ACTIVE" => Ok(Self::Active),
            "PAUSED" => Ok(Self::Paused),
            _ => Err(JobError::StorageFailure),
        }
    }
}

/// One stored root with its registration-time filesystem identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub id: String,
    pub canonical_path: String,
    pub device: u64,
    pub inode: u64,
    pub state: RootState,
    pub registered_at_ms: u64,
    pub updated_at_ms: u64,
    pub last_scan_at_ms: Option<u64>,
    pub next_scan_at_ms: Option<u64>,
}

fn unsigned(value: i64) -> JobResult<u64> {
    u64::try_from(value).map_err(|_| JobError::StorageFailure)
}

/// Every registered root, in registration order.
pub fn list(connection: &Connection) -> JobResult<Vec<Root>> {
    let mut statement = connection.prepare(
        "SELECT id,canonical_path,device,inode,state,registered_at,updated_at,last_scan_at,
         next_scan_at FROM project_roots ORDER BY registered_at,id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, i64>(5)?,
            row.get::<_, i64>(6)?,
            row.get::<_, Option<i64>>(7)?,
            row.get::<_, Option<i64>>(8)?,
        ))
    })?;
    rows.map(|row| {
        let (id, path, device, inode, state, registered, updated, last, next) = row?;
        Ok(Root {
            id,
            canonical_path: path,
            device: unsigned(device)?,
            inode: unsigned(inode)?,
            state: RootState::parse(&state)?,
            registered_at_ms: unsigned(registered)?,
            updated_at_ms: unsigned(updated)?,
            last_scan_at_ms: last.map(unsigned).transpose()?,
            next_scan_at_ms: next.map(unsigned).transpose()?,
        })
    })
    .collect()
}

/// The roots a scan may walk: registered and not paused.
pub fn active(connection: &Connection) -> JobResult<Vec<Root>> {
    Ok(list(connection)?
        .into_iter()
        .filter(|root| root.state == RootState::Active)
        .collect())
}

/// Whether this exact registration still authorizes deletion.
pub fn authorizes(
    connection: &Connection,
    path: &str,
    device: u64,
    inode: u64,
    registration: Option<&str>,
) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM project_roots
         WHERE canonical_path=?1 AND device=?2 AND inode=?3 AND state='ACTIVE'
           AND (?4 IS NULL OR id=?4))",
        rusqlite::params![path, device as i64, inode as i64, registration],
        |row| row.get(0),
    )?)
}

/// The result of [`add`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddOutcome {
    Added,
    AlreadyRegistered,
    /// The path is inside, or contains, another registered root.
    Overlap,
}

fn nested(inner: &str, outer: &str) -> bool {
    inner
        .strip_prefix(outer.trim_end_matches('/'))
        .is_some_and(|rest| rest.starts_with('/'))
}

fn valid(path: &str, now_ms: u64) -> JobResult<()> {
    (path.starts_with('/')
        && path.len() <= arc_ipc::sweep::project::MAX_PATH_BYTES
        && !path.chars().any(char::is_control)
        && now_ms <= arc_ipc::governor::MAX_SAFE_INTEGER)
        .then_some(())
        .ok_or(JobError::InvalidRequest)
}

/// Keep `sweeper.project_roots` equal to "at least one root registered",
/// in the caller's transaction (one `policy.changed` row per change).
fn derive_switch(connection: &Connection, now_ms: u64) -> JobResult<()> {
    let any: bool =
        connection.query_row("SELECT EXISTS(SELECT 1 FROM project_roots)", [], |row| {
            row.get(0)
        })?;
    crate::sweep_switch::set_derived(
        connection,
        arc_ipc::governor::GovernorSwitchKey::SweeperProjectRoots,
        any,
        now_ms,
    )?;
    Ok(())
}

/// Register a canonical directory with its `(device, inode)` identity. A
/// root may not be inside, or contain, another registered root.
pub fn add(
    connection: &mut Connection,
    canonical_path: &str,
    device: u64,
    inode: u64,
    now_ms: u64,
) -> JobResult<AddOutcome> {
    valid(canonical_path, now_ms)?;
    let tx = connection.transaction()?;
    let existing = list(&tx)?;
    if existing
        .iter()
        .any(|root| root.canonical_path == canonical_path)
    {
        return Ok(AddOutcome::AlreadyRegistered);
    }
    if existing.iter().any(|root| {
        nested(canonical_path, &root.canonical_path) || nested(&root.canonical_path, canonical_path)
    }) {
        return Ok(AddOutcome::Overlap);
    }
    let device = i64::try_from(device).map_err(|_| JobError::InvalidRequest)?;
    let inode = i64::try_from(inode).map_err(|_| JobError::InvalidRequest)?;
    tx.execute(
        "INSERT INTO project_roots(id,canonical_path,device,inode,state,registered_at,updated_at)
         VALUES(lower(hex(randomblob(16))),?1,?2,?3,'ACTIVE',?4,?4)",
        rusqlite::params![canonical_path, device, inode, now_ms as i64],
    )?;
    derive_switch(&tx, now_ms)?;
    tx.commit()?;
    Ok(AddOutcome::Added)
}

/// Forget a root and discard its observation in the same transaction.
/// `false` when no root has this path.
pub fn remove(connection: &mut Connection, canonical_path: &str, now_ms: u64) -> JobResult<bool> {
    valid(canonical_path, now_ms)?;
    let tx = connection.transaction()?;
    let removed: Option<String> = rusqlite::OptionalExtension::optional(tx.query_row(
        "DELETE FROM project_roots WHERE canonical_path=?1 RETURNING id",
        [canonical_path],
        |row| row.get(0),
    ))?;
    if let Some(id) = &removed {
        crate::gc_ledger::observation::discard(&tx, arc_ipc::sweep::SweepKind::Project, id)?;
        derive_switch(&tx, now_ms)?;
    }
    let removed = removed.is_some();
    tx.commit()?;
    Ok(removed)
}

/// Pause or resume a root. `None` when no root has this path, otherwise
/// whether the state changed.
pub fn set_state(
    connection: &Connection,
    canonical_path: &str,
    state: RootState,
    now_ms: u64,
) -> JobResult<Option<bool>> {
    valid(canonical_path, now_ms)?;
    let current: Option<String> = rusqlite::OptionalExtension::optional(connection.query_row(
        "SELECT state FROM project_roots WHERE canonical_path=?1",
        [canonical_path],
        |row| row.get(0),
    ))?;
    let Some(current) = current else {
        return Ok(None);
    };
    if RootState::parse(&current)? == state {
        return Ok(Some(false));
    }
    connection.execute(
        "UPDATE project_roots SET state=?2,updated_at=?3 WHERE canonical_path=?1",
        rusqlite::params![canonical_path, state.as_str(), now_ms as i64],
    )?;
    Ok(Some(true))
}

/// Active roots whose periodic pass is due: never scanned, or the recorded
/// next scan time has passed.
pub fn due(connection: &Connection, now_ms: u64) -> JobResult<Vec<Root>> {
    Ok(active(connection)?
        .into_iter()
        .filter(|root| root.next_scan_at_ms.is_none_or(|next| next <= now_ms))
        .collect())
}

/// Record a finished pass over one root and its next due time.
pub fn mark_scanned(
    connection: &Connection,
    id: &str,
    scanned_at_ms: u64,
    next_scan_at_ms: u64,
) -> JobResult<()> {
    let maximum = arc_ipc::governor::MAX_SAFE_INTEGER;
    if scanned_at_ms > maximum || next_scan_at_ms > maximum {
        return Err(JobError::InvalidRequest);
    }
    connection.execute(
        "UPDATE project_roots SET last_scan_at=?2,next_scan_at=?3 WHERE id=?1",
        rusqlite::params![id, scanned_at_ms as i64, next_scan_at_ms as i64],
    )?;
    Ok(())
}

/// The resource type of a non-Git folder recorded in the inventory only.
pub const INVENTORY_RESOURCE_TYPE: &str = "project_folder";

/// Record a non-Git folder under a registered root in the resource
/// inventory (`resource_objects`) only: it never gets a ledger row, so
/// nothing under it is ever deleted (SWP-027).
pub fn record_inventory(
    connection: &Connection,
    canonical_path: &str,
    now_ms: u64,
) -> JobResult<()> {
    valid(canonical_path, now_ms)?;
    connection.execute(
        "INSERT INTO resource_objects(id,resource_type,resource_identity,canonical_path,
         ownership_level,created_at,last_active_at,protected,state)
         VALUES(lower(hex(randomblob(16))),?1,?2,?2,'A/Declared',?3,?3,1,'INVENTORY')
         ON CONFLICT(resource_type,resource_identity) DO UPDATE SET last_active_at=excluded.last_active_at",
        rusqlite::params![INVENTORY_RESOURCE_TYPE, canonical_path, now_ms as i64],
    )?;
    Ok(())
}

/// Project ledger rows a restart left claimed but not yet deleting.
pub fn interrupted_claims(connection: &Connection) -> JobResult<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT id FROM gc_operations WHERE ledger_kind='project'
         AND state IN ('CLAIMED','REVALIDATED') ORDER BY updated_at,id",
    )?;
    let ids = statement.query_map([], |row| row.get(0))?;
    ids.collect::<Result<_, _>>().map_err(Into::into)
}

/// Record the invalidation of any candidates already observed under this root.
pub fn protect_changed_root(connection: &Connection, path: &str, now: u64) -> JobResult<u64> {
    let mut statement = connection.prepare(
        "SELECT g.id FROM gc_operations g JOIN resource_objects r ON r.id=g.resource_id
         WHERE g.ledger_kind='project' AND g.state IN ('DISCOVERED','ELIGIBLE')
           AND coalesce(g.protection_reason,'')<>?2
           AND CASE WHEN json_valid(r.canonical_file_identity)
                    THEN json_extract(r.canonical_file_identity,'$.root.path') END=?1",
    )?;
    let reason = arc_ipc::sweep::project::PROTECTION_PATH_CHANGED;
    let ids = statement
        .query_map(rusqlite::params![path, reason], |row| {
            row.get::<_, String>(0)
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for id in &ids {
        crate::gc_ledger::protect(connection, id, reason, now)?;
    }
    Ok(ids.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gc_ledger::tests::TempDb;
    use arc_ipc::governor::GovernorSwitchKey as Key;

    fn changes(connection: &Connection) -> i64 {
        connection
            .query_row(
                "SELECT count(*) FROM audit_events WHERE event_type='policy.changed'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn switch(connection: &Connection) -> bool {
        crate::sweep_switch::enabled(connection, Key::SweeperProjectRoots).unwrap()
    }

    #[test]
    fn the_derived_switch_follows_the_first_and_last_root_with_one_audit_row_each() {
        let mut db = TempDb::new("roots-switch");
        let c = db.connection();
        assert!(!switch(c));
        assert_eq!(add(c, "/w/a", 1, 2, 10).unwrap(), AddOutcome::Added);
        assert!(switch(c));
        assert_eq!(changes(c), 1);
        assert_eq!(add(c, "/w/b", 1, 3, 11).unwrap(), AddOutcome::Added);
        assert_eq!(
            add(c, "/w/b", 1, 3, 12).unwrap(),
            AddOutcome::AlreadyRegistered
        );
        assert_eq!(changes(c), 1, "a second root does not change the switch");
        assert!(remove(c, "/w/a", 13).unwrap());
        assert!(switch(c));
        assert!(!remove(c, "/w/a", 14).unwrap());
        assert!(remove(c, "/w/b", 15).unwrap());
        assert!(!switch(c));
        assert_eq!(changes(c), 2);
        assert!(list(c).unwrap().is_empty());
    }

    #[test]
    fn overlapping_roots_are_refused_and_pause_hides_a_root_from_scans() {
        let mut db = TempDb::new("roots-overlap");
        let c = db.connection();
        add(c, "/w/a", 1, 2, 10).unwrap();
        assert_eq!(add(c, "/w/a/inner", 1, 4, 11).unwrap(), AddOutcome::Overlap);
        assert_eq!(add(c, "/w", 1, 5, 11).unwrap(), AddOutcome::Overlap);
        assert_eq!(add(c, "/w/ab", 1, 6, 11).unwrap(), AddOutcome::Added);
        assert_eq!(add(c, "relative", 1, 6, 11), Err(JobError::InvalidRequest));
        assert_eq!(
            set_state(c, "/w/a", RootState::Paused, 12).unwrap(),
            Some(true)
        );
        assert_eq!(
            set_state(c, "/w/a", RootState::Paused, 13).unwrap(),
            Some(false)
        );
        assert_eq!(set_state(c, "/w/zz", RootState::Paused, 13).unwrap(), None);
        let walkable: Vec<_> = due(c, 20)
            .unwrap()
            .into_iter()
            .map(|r| r.canonical_path)
            .collect();
        assert_eq!(walkable, ["/w/ab"]);
        let ab = list(c)
            .unwrap()
            .into_iter()
            .find(|r| r.canonical_path == "/w/ab")
            .unwrap();
        mark_scanned(c, &ab.id, 20, 20 + 86_400_000).unwrap();
        assert!(due(c, 21).unwrap().is_empty());
        assert_eq!(due(c, 20 + 86_400_000).unwrap().len(), 1);
        set_state(c, "/w/a", RootState::Active, 30).unwrap();
        assert_eq!(active(c).unwrap().len(), 2);
    }

    #[test]
    fn a_delete_requires_the_active_registration_and_its_identity() {
        let mut db = TempDb::new("roots-authorization");
        let c = db.connection();
        add(c, "/w/a", 1, 2, 10).unwrap();
        let original = &list(c).unwrap()[0].id;
        assert!(authorizes(c, "/w/a", 1, 2, Some(original)).unwrap());
        assert!(!authorizes(c, "/w/a", 1, 9, Some(original)).unwrap());
        set_state(c, "/w/a", RootState::Paused, 11).unwrap();
        assert!(!authorizes(c, "/w/a", 1, 2, Some(original)).unwrap());
        remove(c, "/w/a", 12).unwrap();
        add(c, "/w/a", 1, 2, 13).unwrap();
        assert!(!authorizes(c, "/w/a", 1, 2, Some(original)).unwrap());
        assert!(authorizes(c, "/w/a", 1, 2, None).unwrap());
    }

    #[test]
    fn a_non_git_folder_is_inventory_only_and_interrupted_claims_are_listed() {
        let mut db = TempDb::new("roots-inventory");
        let c = db.connection();
        record_inventory(c, "/w/a/notes", 10).unwrap();
        record_inventory(c, "/w/a/notes", 11).unwrap();
        let (rows, ledger): (i64, i64) = c
        .query_row(
            "SELECT (SELECT count(*) FROM resource_objects WHERE resource_type='project_folder'),
             (SELECT count(*) FROM gc_operations)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
        assert_eq!((rows, ledger), (1, 0));
        assert!(interrupted_claims(c).unwrap().is_empty());
    }
}
