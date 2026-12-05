//! Lane B storage on the single writer: ARC's first observation and
//! reference history of Docker images and volumes (`resource_objects`, one
//! row per resource, shared with the GC ledger) and the `LOCAL_CONTAINER`
//! Job windows used as last-use evidence (SWP-035). Ledger transitions go
//! through `arc_storage::gc_ledger`.
use super::{
    inventory::Inventory,
    plan::{image_key, volume_key, Facts, History, JobWindow},
};
use arc_ipc::sweep::docker as wire;
use arc_storage::jobs::{JobError, JobResult};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeMap;

/// How far back ARC Job records are read.
const JOB_LOOKBACK_MS: u64 = 400 * 24 * 60 * 60 * 1000;
const MAX_JOBS: i64 = 10_000;
const OWNERSHIP: &str = "A/Declared";

pub(crate) type Histories = BTreeMap<(String, String), History>;

fn keys(inventory: &Inventory) -> Vec<(&'static str, String, String, String)> {
    let images = inventory.images.iter().map(|i| {
        (
            wire::RESOURCE_IMAGE,
            i.id.clone(),
            i.id.clone(),
            i.created.clone(),
        )
    });
    let volumes = inventory.volumes.iter().map(|v| {
        (
            wire::RESOURCE_VOLUME,
            v.identity(),
            v.name.clone(),
            v.created.clone(),
        )
    });
    images.chain(volumes).collect()
}

fn unsigned(value: Option<i64>) -> Option<u64> {
    value.and_then(|v| u64::try_from(v).ok())
}

/// ARC's history of every observed image and volume, plus the Job windows.
pub(crate) fn read(
    connection: &Connection,
    inventory: &Inventory,
    now: u64,
) -> JobResult<(Histories, Vec<JobWindow>)> {
    let mut histories = Histories::new();
    let mut statement = connection.prepare_cached(
        "SELECT created_at,last_active_at FROM resource_objects
         WHERE resource_type=?1 AND resource_identity=?2",
    )?;
    for (resource, identity, _, _) in keys(inventory) {
        let row: Option<(Option<i64>, Option<i64>)> = statement
            .query_row(params![resource, identity], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        if let Some((created, last)) = row {
            histories.insert(
                (resource.to_owned(), identity),
                History {
                    first_observed_ms: unsigned(created).unwrap_or(now),
                    last_active_ms: unsigned(last),
                },
            );
        }
    }
    // A Job's window opens at its registration: the engine can record a tag
    // before ARC has verified the child, and never before the Job existed.
    let cutoff = now.saturating_sub(JOB_LOOKBACK_MS) as i64;
    let mut statement = connection.prepare(
        "SELECT MIN(COALESCE(started_at,created_at),created_at),finished_at FROM jobs
         WHERE locality='LOCAL_CONTAINER' AND created_at>=?1
         ORDER BY created_at DESC LIMIT ?2",
    )?;
    let jobs = statement
        .query_map(params![cutoff, MAX_JOBS], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?))
        })?
        .filter_map(|row| match row {
            Ok((start, end)) => Some(Ok(JobWindow {
                start_ms: unsigned(start)?,
                end_ms: unsigned(end).unwrap_or(now),
            })),
            Err(error) => Some(Err(JobError::from(error))),
        })
        .collect::<JobResult<Vec<_>>>()?;
    Ok((histories, jobs))
}

/// Record this snapshot: a resource seen for the first time is first
/// observed `now`; one a container references was in use `now`.
pub(crate) fn observe(connection: &Connection, inventory: &Inventory, now: u64) -> JobResult<()> {
    let facts = Facts::new(&inventory.containers);
    let referenced = facts.referenced();
    let mut insert = connection.prepare_cached(
        "INSERT INTO resource_objects(id,resource_type,resource_identity,canonical_path,
         canonical_file_identity,ownership_level,created_at,protected,state)
         VALUES(lower(hex(randomblob(16))),?1,?2,?3,?4,?5,?6,0,'TRACKED')
         ON CONFLICT(resource_type,resource_identity) DO NOTHING",
    )?;
    let mut touch = connection.prepare_cached(
        "UPDATE resource_objects SET last_active_at=MAX(COALESCE(last_active_at,0),?3)
         WHERE resource_type=?1 AND resource_identity=?2",
    )?;
    for (resource, identity, reference, fingerprint) in keys(inventory) {
        insert.execute(params![
            resource,
            identity,
            reference,
            fingerprint,
            OWNERSHIP,
            now as i64
        ])?;
        let key = if resource == wire::RESOURCE_IMAGE {
            image_key(&reference)
        } else {
            volume_key(&reference)
        };
        if referenced.contains(&key) {
            touch.execute(params![resource, identity, now as i64])?;
        }
    }
    Ok(())
}

pub(crate) const OWNERSHIP_LEVEL: &str = OWNERSHIP;
