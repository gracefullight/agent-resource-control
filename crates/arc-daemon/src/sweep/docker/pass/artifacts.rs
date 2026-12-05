//! SWP-025: which containers ARC created, decided once per pass before any
//! claim (scope: Docker containers, and their anonymous volumes, created by
//! an ARC-tracked Job on a local context; SRS L1609, 12.15).
//!
//! Evidence, both required (ATTESTED, two independent sources):
//! 1. the id the Job's own Docker CLI wrote to the `--cidfile` that `arcctl
//!    exec` added under `<ARC data dir>/docker-artifacts/<job id>/` ("Write the
//!    container ID to the file",
//!    <https://docs.docker.com/reference/cli/docker/container/run/>), read only
//!    after the Job has ended;
//! 2. `docker inspect` of that id on this pass's engine, whose context the
//!    compatibility check proved local (`Endpoints.docker.Host` of the
//!    current context, <https://docs.docker.com/engine/manage-resources/contexts/>),
//!    showing a `Created` time inside the Job window (inspect returns the
//!    object's low-level information as a JSON array,
//!    <https://docs.docker.com/reference/cli/docker/inspect/>; `Created` and
//!    `Mounts` are `ContainerJSONBase.Created` and `[]MountPoint`,
//!    <https://pkg.go.dev/github.com/docker/docker/api/types/container>).
//!
//! The anonymous volumes are recorded at that capture from the container's
//! `Mounts` (`Type` `volume`, `Name` the volume name), each only when the
//! engine labels it `com.docker.volume.anonymous` (set on a volume created
//! without a name since Engine 23.0, moby/moby#44216) and its `CreatedAt`
//! falls in the Job window. `CreatedAt` has whole-second precision
//! (<https://docs.docker.com/reference/cli/docker/volume/inspect/>), so the
//! window opens at the start's whole second.
//!
//! A stopped container created inside a captured Job's window without the
//! captured id is INFERRED: a time-window coincidence is never ownership, so
//! it is recorded as a protected skip. Names and labels are never evidence;
//! a remote context never gets a cidfile, so it records nothing.
use super::super::{
    inventory::{Container, Inventory},
    plan::{Decision, Facts, Origin},
};
use super::Ctx;
use arc_ipc::sweep::docker as wire;
use arc_storage::container_artifacts::{self as artifacts, Artifact, ArtifactVolume};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// The engine's longest id plus slack; a larger cidfile is not an id.
const MAX_CIDFILE_BYTES: u64 = 128;

/// The container origins of one inventory snapshot.
#[derive(Debug, Default)]
pub(super) struct Origins {
    /// Container id -> the Job that created it.
    pub(super) arc: BTreeMap<String, String>,
    pub(super) inferred: BTreeSet<String>,
}

fn data_dir() -> Option<PathBuf> {
    arc_core::database_path()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// The id in a regular, non-symlink cidfile of at most a few bytes.
fn read_cid(path: &Path) -> Option<String> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_CIDFILE_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    let id = text.trim();
    wire::valid_container_id(id).then(|| id.to_owned())
}

fn stopped(c: &Container) -> bool {
    !c.running && matches!(c.status.as_str(), "exited" | "created" | "dead")
}

/// The anonymous volumes `c` was created with inside `[start, end]`.
fn anonymous_volumes(
    c: &Container,
    inventory: &Inventory,
    start: u64,
    end: u64,
) -> Vec<ArtifactVolume> {
    let volumes: HashMap<&str, _> = inventory
        .volumes
        .iter()
        .map(|v| (v.name.as_str(), v))
        .collect();
    let opens = start / 1000 * 1000;
    let mut seen = HashSet::new();
    c.volumes
        .iter()
        .filter_map(|name| volumes.get(name.as_str()))
        .filter(|v| v.anonymous() && v.created_ms.is_some_and(|at| opens <= at && at <= end))
        .filter(|v| seen.insert(v.name.clone()))
        .take(wire::MAX_ANONYMOUS_VOLUMES)
        .map(|v| ArtifactVolume {
            name: v.name.clone(),
            created: v.created.clone(),
        })
        .collect()
}

/// Read every ended captured Job's cidfile not yet recorded, corroborate it
/// with this snapshot, record the artifacts, and name every container's
/// origin. Without a data directory nothing is captured or inferred.
pub(super) async fn capture(
    ctx: &Ctx<'_>,
    inventory: &Inventory,
    now: u64,
) -> Result<Origins, &'static str> {
    let Some(data) = data_dir() else {
        return Ok(Origins::default());
    };
    let (jobs, recorded) = ctx
        .store(move |c| {
            Ok((
                artifacts::ended_container_jobs(c, now)?,
                artifacts::recorded_jobs(c)?,
            ))
        })
        .await?;
    let recorded: HashSet<String> = recorded.into_iter().collect();
    let containers: HashMap<&str, &Container> = inventory
        .containers
        .iter()
        .map(|c| (c.id.as_str(), c))
        .collect();
    let (mut windows, mut found) = (Vec::new(), Vec::new());
    for job in jobs {
        let Some(dir) = wire::artifact_dir(&data, &job.job_id) else {
            continue;
        };
        if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        windows.push((job.start_ms, job.end_ms));
        if recorded.contains(&job.job_id) {
            continue;
        }
        let Some(id) = read_cid(&dir.join(wire::CIDFILE)) else {
            continue;
        };
        let Some(c) = containers.get(id.as_str()) else {
            continue;
        };
        if !c
            .created_ms
            .is_some_and(|at| job.start_ms <= at && at <= job.end_ms)
        {
            continue;
        }
        found.push(Artifact {
            container_id: id,
            job_id: job.job_id.clone(),
            created: c.created.clone(),
            volumes: anonymous_volumes(c, inventory, job.start_ms, job.end_ms),
        });
    }
    let tracked = ctx
        .store(move |c| {
            for artifact in &found {
                artifacts::record(c, artifact, now)?;
            }
            artifacts::tracked(c)
        })
        .await?;
    let mut origins = Origins::default();
    let known: HashSet<&str> = tracked.iter().map(|a| a.container_id.as_str()).collect();
    for artifact in &tracked {
        if containers
            .get(artifact.container_id.as_str())
            .is_some_and(|c| c.created == artifact.created)
        {
            origins
                .arc
                .insert(artifact.container_id.clone(), artifact.job_id.clone());
        }
    }
    for c in &inventory.containers {
        let in_window = c.created_ms.is_some_and(|at| {
            windows
                .iter()
                .any(|(start, end)| *start <= at && at <= *end)
        });
        if in_window && stopped(c) && !known.contains(c.id.as_str()) {
            origins.inferred.insert(c.id.clone());
        }
    }
    Ok(origins)
}

/// Add the origin decisions: an ARC-created stopped container is a
/// candidate once its Job has ended (its age does not matter; the 12.15
/// exclusions still apply); an INFERRED one not already a candidate of the
/// engine rules is recorded protected. Every other decision is unchanged.
pub(super) fn apply(decisions: &mut Vec<Decision>, inventory: &Inventory, origins: &Origins) {
    let facts = Facts::new(&inventory.containers);
    for c in inventory.containers.iter().filter(|c| stopped(c)) {
        let origin = match origins.arc.get(&c.id) {
            Some(job_id) => Origin::ArcCreated {
                job_id: job_id.clone(),
            },
            None if origins.inferred.contains(&c.id) => Origin::Inferred,
            None => continue,
        };
        let existing = decisions
            .iter_mut()
            .find(|d| d.resource_type == wire::RESOURCE_CONTAINER && d.identity == c.id);
        let arc = matches!(origin, Origin::ArcCreated { .. });
        match existing {
            // An old container keeps its engine decision unless ARC made it.
            Some(_) if !arc => {}
            Some(d) => {
                d.class = wire::CLASS_ARC_CONTAINER;
                d.evidence = wire::EVIDENCE_ARC_JOB_ENDED;
                d.estimated = true;
                d.origin = origin;
            }
            None => {
                let exclusion = facts.exclusion("", &c.labels, c.project());
                decisions.push(Decision {
                    resource_type: wire::RESOURCE_CONTAINER,
                    identity: c.id.clone(),
                    reference: c.id.clone(),
                    fingerprint: c.created.clone(),
                    class: if arc {
                        wire::CLASS_ARC_CONTAINER
                    } else {
                        wire::CLASS_CONTAINER
                    },
                    display: format!("container {}", super::super::plan::short(&c.id)),
                    last_use_ms: c.last_ms(),
                    evidence: if arc {
                        wire::EVIDENCE_ARC_JOB_ENDED
                    } else {
                        wire::EVIDENCE_CONTAINER_STATE
                    },
                    estimated: true,
                    bytes: c.size,
                    protection: if arc {
                        exclusion
                    } else {
                        exclusion.or(Some(wire::PROTECTION_ORIGIN_INFERRED))
                    },
                    origin,
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "artifacts_tests.rs"]
mod tests;
