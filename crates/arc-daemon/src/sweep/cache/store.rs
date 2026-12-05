//! The cache kind's writer reads: the tracked-build scopes with their runs,
//! the prior inventory of incremental rescans, the two extra switches and
//! the interrupted claims. Every function runs on the single writer; none
//! touches the filesystem.
use arc_ipc::{governor::GovernorSwitchKey as Key, sweep::birth::LEVEL_PROVEN};
use arc_storage::{
    artifact_records::{self, Record},
    jobs::{JobError, JobResult},
    sweep_switch,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;

/// `resource_objects.resource_type` of a tracked build's directory (the
/// CLI recognizer records births with it).
pub(super) const SCOPE_TYPE: &str = "cache_scope";
/// A rebuildable cache or build output under a scope.
pub(super) const BUILD_TYPE: &str = "rebuildable_cache";
/// A shared dependency cache (`node_modules`, `.venv` ...) under a scope.
pub(super) const SHARED_TYPE: &str = "shared_dependency_cache";
const MAX_SCOPES: i64 = 1000;
const MAX_RUNS: i64 = 1000;

/// One tracked run in a scope: from the job's registration to the birth
/// report sent after its exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Run {
    pub(super) started_ms: u64,
    pub(super) ended_ms: u64,
}

/// One tracked build's directory with every recorded run there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Scope {
    pub(super) path: String,
    /// `device:inode` recorded at birth.
    pub(super) file_identity: String,
    /// `(job id, run)`, oldest first.
    pub(super) runs: Vec<(String, Run)>,
}

fn unsigned(value: i64) -> JobResult<u64> {
    u64::try_from(value).map_err(|_| JobError::StorageFailure)
}

/// Every PROVEN scope with at least one `cache` birth.
pub(super) fn scopes(connection: &Connection) -> JobResult<Vec<Scope>> {
    let mut statement = connection.prepare(
        "SELECT r.id,r.canonical_path,r.canonical_file_identity FROM resource_objects r
         WHERE r.resource_type=?1 AND r.ownership_level=?2 AND r.canonical_path IS NOT NULL
         AND r.canonical_file_identity IS NOT NULL
         AND EXISTS(SELECT 1 FROM resource_births_gc b WHERE b.resource_id=r.id
             AND b.sweep_kind='cache')
         ORDER BY r.created_at,r.id LIMIT ?3",
    )?;
    let found = statement
        .query_map(params![SCOPE_TYPE, LEVEL_PROVEN, MAX_SCOPES], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut runs = connection.prepare(
        "SELECT b.job_id,l.registered_at_ms,b.observed_at FROM resource_births_gc b
         JOIN job_lifecycle l ON l.job_id=b.job_id
         WHERE b.resource_id=?1 AND b.sweep_kind='cache'
         ORDER BY b.observed_at,b.rowid LIMIT ?2",
    )?;
    let mut scopes = Vec::with_capacity(found.len());
    for (id, path, file_identity) in found {
        let mut scope = Scope {
            path,
            file_identity,
            runs: Vec::new(),
        };
        let rows = runs.query_map(params![id, MAX_RUNS], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (job, started, ended) = row?;
            let run = Run {
                started_ms: unsigned(started)?,
                ended_ms: unsigned(ended)?,
            };
            scope.runs.push((job, run));
        }
        scopes.push(scope);
    }
    Ok(scopes)
}

/// Whether any `cache` birth was ever recorded (the kind's one scope).
pub(super) fn has_scope(connection: &Connection) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM resource_births_gc WHERE sweep_kind='cache')",
        [],
        |r| r.get(0),
    )?)
}

/// The latest inventory of every recorded cache, keyed by its resource
/// identity (`device:inode@path`).
pub(super) fn priors(connection: &Connection) -> JobResult<HashMap<String, Record>> {
    Ok(
        artifact_records::by_identity(connection, &[BUILD_TYPE, SHARED_TYPE])?
            .into_iter()
            .collect(),
    )
}

/// The switches a pass reads besides the owned gate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Switches {
    pub(super) shared_cache: bool,
    pub(super) disk_pressure: bool,
}

pub(super) fn switches(connection: &Connection) -> JobResult<Switches> {
    Ok(Switches {
        shared_cache: sweep_switch::enabled(connection, Key::SweeperSharedCache)?,
        disk_pressure: sweep_switch::enabled(connection, Key::SweeperDiskPressure)?,
    })
}

/// The `resource_objects` id behind one ledger row.
pub(super) fn resource_id(connection: &Connection, ledger_id: &str) -> JobResult<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT resource_id FROM gc_operations WHERE id=?1",
            [ledger_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// Claims and revalidations of this kind interrupted by a restart.
pub(super) fn interrupted(connection: &Connection) -> JobResult<Vec<String>> {
    let mut statement = connection.prepare(concat!(
        "SELECT id FROM gc_operations WHERE ",
        arc_storage::ledger_kind!(),
        "='cache' AND state IN ('CLAIMED','REVALIDATED') ORDER BY updated_at,id"
    ))?;
    let ids = statement.query_map([], |row| row.get(0))?;
    ids.collect::<Result<_, _>>().map_err(Into::into)
}
