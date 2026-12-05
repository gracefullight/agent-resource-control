//! ARC-created Docker containers and their anonymous volumes (SWP-025).
//!
//! Scope (SRS L1609, 12.15): Docker containers, and their anonymous volumes,
//! created by an ARC-tracked Job on a local context. No migration: an
//! artifact is recorded in `resource_objects` under its own resource types,
//! which no ledger, Reaper or birth query reads:
//!
//! - [`RESOURCE_ARTIFACT`]: identity = the container id, `canonical_path` =
//!   the owning Job id, `canonical_file_identity` = the engine's `Created`
//!   text, `ownership_level` = `ATTESTED` (two independent sources: the id the
//!   Job's own Docker CLI wrote to its `--cidfile`, and `docker inspect`
//!   showing a `Created` time inside that Job's window on the local engine).
//! - [`RESOURCE_ARTIFACT_VOLUME`]: identity = `<container id>/<volume name>`,
//!   `canonical_path` = the volume name, `canonical_file_identity` = its
//!   `CreatedAt`, one row per anonymous volume recorded at capture time.
//!
//! `state` is `TRACKED` until the Docker pass has handled the container and
//! every recorded volume, then `RELEASED`. Names and labels are never
//! evidence; the Job row still holds no command. The deletions themselves go
//! through `gc_ledger` on the ordinary `docker_container`/`docker_volume`
//! rows.
use crate::jobs::{JobError, JobResult};
use arc_ipc::sweep::{birth::LEVEL_ATTESTED, docker as wire};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeMap;

pub const RESOURCE_ARTIFACT: &str = "docker_container_artifact";
pub const RESOURCE_ARTIFACT_VOLUME: &str = "docker_artifact_volume";
const TRACKED: &str = "TRACKED";
const RELEASED: &str = "RELEASED";
/// How far back ended Jobs are considered, and how many.
const LOOKBACK_MS: u64 = 400 * 24 * 60 * 60 * 1000;
const MAX_JOBS: i64 = 1000;
const MAX_ARTIFACTS: i64 = 10_000;

/// An ended `LOCAL_CONTAINER` Job and its window (registration to finish).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerJob {
    pub job_id: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactVolume {
    pub name: String,
    /// The engine's `CreatedAt` text; a re-created volume differs.
    pub created: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub container_id: String,
    pub job_id: String,
    /// The engine's `Created` text; a different one is another container.
    pub created: String,
    /// The anonymous volumes still recorded (`TRACKED`).
    pub volumes: Vec<ArtifactVolume>,
}

fn unsigned(value: Option<i64>) -> Option<u64> {
    value.and_then(|v| u64::try_from(v).ok())
}

/// The ended `LOCAL_CONTAINER` Jobs of the lookback window, newest first.
pub fn ended_container_jobs(c: &Connection, now: u64) -> JobResult<Vec<ContainerJob>> {
    let cutoff = now.saturating_sub(LOOKBACK_MS) as i64;
    let mut statement = c.prepare_cached(
        "SELECT id,MIN(COALESCE(started_at,created_at),created_at),finished_at FROM jobs
         WHERE locality='LOCAL_CONTAINER' AND finished_at IS NOT NULL AND created_at>=?1
         ORDER BY created_at DESC LIMIT ?2",
    )?;
    let rows = statement.query_map(params![cutoff, MAX_JOBS], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<i64>>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })?;
    let mut jobs = Vec::new();
    for row in rows {
        let (job_id, start, end) = row?;
        if let (true, Some(start_ms), Some(end_ms)) =
            (wire::valid_job_id(&job_id), unsigned(start), unsigned(end))
        {
            jobs.push(ContainerJob {
                job_id,
                start_ms,
                end_ms,
            });
        }
    }
    Ok(jobs)
}

/// The Job ids whose capture is already recorded (any state).
pub fn recorded_jobs(c: &Connection) -> JobResult<Vec<String>> {
    let mut statement = c.prepare_cached(
        "SELECT canonical_path FROM resource_objects WHERE resource_type=?1
         AND canonical_path IS NOT NULL ORDER BY created_at DESC LIMIT ?2",
    )?;
    let rows = statement.query_map(params![RESOURCE_ARTIFACT, MAX_ARTIFACTS], |r| r.get(0))?;
    rows.collect::<Result<_, _>>().map_err(JobError::from)
}

/// Record one corroborated artifact and its anonymous volumes. A container
/// already recorded keeps its first record.
pub fn record(c: &Connection, artifact: &Artifact, now: u64) -> JobResult<()> {
    if !wire::valid_container_id(&artifact.container_id) || !wire::valid_job_id(&artifact.job_id) {
        return Err(JobError::InvalidRequest);
    }
    let mut insert = c.prepare_cached(
        "INSERT INTO resource_objects(id,resource_type,resource_identity,canonical_path,
         canonical_file_identity,ownership_level,created_at,protected,state)
         VALUES(lower(hex(randomblob(16))),?1,?2,?3,?4,?5,?6,0,?7)
         ON CONFLICT(resource_type,resource_identity) DO NOTHING",
    )?;
    let inserted = insert.execute(params![
        RESOURCE_ARTIFACT,
        artifact.container_id,
        artifact.job_id,
        artifact.created,
        LEVEL_ATTESTED,
        now as i64,
        TRACKED
    ])?;
    if inserted == 0 {
        return Ok(());
    }
    for volume in &artifact.volumes {
        insert.execute(params![
            RESOURCE_ARTIFACT_VOLUME,
            format!("{}/{}", artifact.container_id, volume.name),
            volume.name,
            volume.created,
            LEVEL_ATTESTED,
            now as i64,
            TRACKED
        ])?;
    }
    Ok(())
}

/// Every `TRACKED` artifact with its `TRACKED` volumes.
pub fn tracked(c: &Connection) -> JobResult<Vec<Artifact>> {
    let mut statement = c.prepare_cached(
        "SELECT resource_identity,canonical_path,canonical_file_identity FROM resource_objects
         WHERE resource_type=?1 AND state=?2 ORDER BY created_at,resource_identity LIMIT ?3",
    )?;
    let rows = statement.query_map(params![RESOURCE_ARTIFACT, TRACKED, MAX_ARTIFACTS], |r| {
        Ok(Artifact {
            container_id: r.get(0)?,
            job_id: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            created: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            volumes: Vec::new(),
        })
    })?;
    let mut artifacts: BTreeMap<String, Artifact> = BTreeMap::new();
    for row in rows {
        let artifact = row?;
        artifacts.insert(artifact.container_id.clone(), artifact);
    }
    let mut statement = c.prepare_cached(
        "SELECT resource_identity,canonical_path,canonical_file_identity FROM resource_objects
         WHERE resource_type=?1 AND state=?2 ORDER BY resource_identity",
    )?;
    let rows = statement.query_map(params![RESOURCE_ARTIFACT_VOLUME, TRACKED], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
        ))
    })?;
    for row in rows {
        let (identity, name, created) = row?;
        let Some((container, _)) = identity.split_once('/') else {
            continue;
        };
        if let (Some(artifact), Some(name)) = (artifacts.get_mut(container), name) {
            artifact.volumes.push(ArtifactVolume {
                name,
                created: created.unwrap_or_default(),
            });
        }
    }
    Ok(artifacts.into_values().collect())
}

/// One recorded volume was removed or can no longer be ARC's.
pub fn release_volume(c: &Connection, container_id: &str, name: &str) -> JobResult<()> {
    c.execute(
        "UPDATE resource_objects SET state=?3 WHERE resource_type=?1 AND resource_identity=?2",
        params![
            RESOURCE_ARTIFACT_VOLUME,
            format!("{container_id}/{name}"),
            RELEASED
        ],
    )?;
    Ok(())
}

/// The artifact is fully handled: its container is gone and no recorded
/// volume remains.
pub fn release(c: &Connection, container_id: &str) -> JobResult<()> {
    c.execute(
        "UPDATE resource_objects SET state=?3 WHERE resource_type=?1 AND resource_identity=?2",
        params![RESOURCE_ARTIFACT, container_id, RELEASED],
    )?;
    Ok(())
}

/// The inventory fields of one ledger row (phase-3-closeout interface): for
/// an ARC-created `docker_container` row, `Some` of its recorded anonymous
/// volume names (`origin = arc_created`); `None` for any other row.
pub fn inventory_fields(c: &Connection, ledger_id: &str) -> JobResult<Option<Vec<String>>> {
    let container: Option<String> = c
        .query_row(
            "SELECT r.resource_identity FROM gc_operations g JOIN resource_objects r
             ON r.id=g.resource_id WHERE g.id=?1 AND r.resource_type=?2 AND r.ownership_level=?3",
            params![ledger_id, wire::RESOURCE_CONTAINER, LEVEL_ATTESTED],
            |r| r.get(0),
        )
        .optional()?;
    let Some(container) = container else {
        return Ok(None);
    };
    let recorded: Option<i64> = c
        .query_row(
            "SELECT 1 FROM resource_objects WHERE resource_type=?1 AND resource_identity=?2",
            params![RESOURCE_ARTIFACT, container],
            |r| r.get(0),
        )
        .optional()?;
    if recorded.is_none() {
        return Ok(None);
    }
    let mut statement = c.prepare_cached(
        "SELECT canonical_path FROM resource_objects WHERE resource_type=?1
         AND resource_identity>=?2 AND resource_identity<?3 AND canonical_path IS NOT NULL
         ORDER BY resource_identity LIMIT ?4",
    )?;
    let rows = statement.query_map(
        params![
            RESOURCE_ARTIFACT_VOLUME,
            format!("{container}/"),
            format!("{container}0"),
            wire::MAX_ANONYMOUS_VOLUMES as i64
        ],
        |r| r.get(0),
    )?;
    Ok(Some(rows.collect::<Result<_, _>>()?))
}

#[cfg(test)]
#[path = "container_artifacts/tests.rs"]
mod tests;
