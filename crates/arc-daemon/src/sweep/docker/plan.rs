//! The Docker Sweep decisions (SRS 12.15), a pure function of one inventory
//! snapshot, ARC's history and the switches. No engine or database access.
//!
//! - Images: dangling, or unreferenced and unused for 30 days.
//! - Containers: `exited`/`created`/`dead` for 30 days.
//! - Volumes: unattached for 90 days; named ones only while
//!   `sweeper.docker_named_volumes` is ON (otherwise recorded, protected).
//! - Exclusions, in order: `arc.protect=true`, a Compose project with a
//!   running service, a running container's reference; an image or volume a
//!   stopped container still references is not a candidate.
//! - Last use (SWP-035), always Estimated for images and volumes: the latest
//!   of ARC's first observation, ARC's recorded reference history, the
//!   engine times of containers that reference it and the end of an ARC
//!   `LOCAL_CONTAINER` Job (`docker build`/`docker run`) whose window
//!   contains the engine's creation or last-tag time of the image or volume,
//!   or in which the engine created a container from the image (its event
//!   history, for a `docker run --rm` that leaves no container). Job rows
//!   hold no command by design, so the link is the Job's time window.
use super::inventory::{Container, Inventory, COMPOSE_LABEL};
use arc_ipc::sweep::docker::{self as wire, PROTECT_LABEL};
use std::collections::{BTreeMap, BTreeSet};

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// ARC's record of one Docker resource (`resource_objects`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct History {
    pub(crate) first_observed_ms: u64,
    pub(crate) last_active_ms: Option<u64>,
}

/// An ARC Job classified `LOCAL_CONTAINER` (docker build/run).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JobWindow {
    pub(crate) start_ms: u64,
    pub(crate) end_ms: u64,
}

/// Who created a container candidate (SWP-025). Volumes and images are
/// always [`Origin::Engine`] here; the anonymous volumes of an ARC-created
/// container are decided by the pass's artifact-volume step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    /// The engine rules only (`sweeper.docker` on a local engine).
    Engine,
    /// ATTESTED: the id the Job's own Docker CLI wrote to its `--cidfile`,
    /// and `docker inspect` `Created` inside that Job's window.
    ArcCreated { job_id: String },
    /// Created inside a captured Job's window only: inventory only.
    Inferred,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decision {
    pub(crate) resource_type: &'static str,
    pub(crate) identity: String,
    /// The engine reference used by inspect and delete (id or name).
    pub(crate) reference: String,
    /// The engine's creation time; a different one is another resource.
    pub(crate) fingerprint: String,
    pub(crate) class: &'static str,
    pub(crate) display: String,
    pub(crate) last_use_ms: Option<u64>,
    pub(crate) evidence: &'static str,
    pub(crate) estimated: bool,
    pub(crate) bytes: Option<u64>,
    pub(crate) protection: Option<&'static str>,
    pub(crate) origin: Origin,
}

#[derive(Debug, Default)]
pub(crate) struct Facts {
    running_projects: BTreeSet<String>,
    running_refs: BTreeSet<String>,
    compose_refs: BTreeSet<String>,
    any_refs: BTreeSet<String>,
    /// The latest engine time of any container referencing the key.
    container_last: BTreeMap<String, u64>,
}
impl Facts {
    pub(crate) fn new(containers: &[Container]) -> Self {
        let mut facts = Self::default();
        for c in containers.iter().filter(|c| c.running) {
            if let Some(project) = c.project() {
                facts.running_projects.insert(project.to_owned());
            }
        }
        for c in containers {
            let in_running_project = c
                .project()
                .is_some_and(|p| facts.running_projects.contains(p));
            let keys =
                std::iter::once(image_key(&c.image)).chain(c.volumes.iter().map(|v| volume_key(v)));
            for key in keys {
                if c.running {
                    facts.running_refs.insert(key.clone());
                }
                if in_running_project {
                    facts.compose_refs.insert(key.clone());
                }
                if let Some(at) = c.last_ms() {
                    let entry = facts.container_last.entry(key.clone()).or_default();
                    *entry = (*entry).max(at);
                }
                facts.any_refs.insert(key);
            }
        }
        facts
    }
    /// Keys every container references (recorded as ARC's history).
    pub(crate) fn referenced(&self) -> &BTreeSet<String> {
        &self.any_refs
    }
    /// The exclusion of one resource, in the SRS order.
    pub(crate) fn exclusion(
        &self,
        key: &str,
        labels: &BTreeMap<String, String>,
        project: Option<&str>,
    ) -> Option<&'static str> {
        let (name, value) = PROTECT_LABEL.split_once('=').unwrap_or((PROTECT_LABEL, ""));
        if labels.get(name).is_some_and(|v| v == value) {
            Some(wire::PROTECTION_PROTECTED_LABEL)
        } else if self.compose_refs.contains(key)
            || project.is_some_and(|p| self.running_projects.contains(p))
        {
            Some(wire::PROTECTION_COMPOSE_RUNNING)
        } else if self.running_refs.contains(key) {
            Some(wire::PROTECTION_RUNNING_CONTAINER)
        } else if self.any_refs.contains(key) {
            Some(wire::PROTECTION_CONTAINER_REFERENCE)
        } else {
            None
        }
    }
}

pub(crate) fn image_key(id: &str) -> String {
    format!("image:{id}")
}
pub(crate) fn volume_key(name: &str) -> String {
    format!("volume:{name}")
}

pub(crate) fn short(id: &str) -> &str {
    let id = id.strip_prefix("sha256:").unwrap_or(id);
    &id[..id.len().min(12)]
}

/// The end of the latest Job window that contains `at`.
fn window_end(jobs: &[JobWindow], at: u64) -> Option<u64> {
    jobs.iter()
        .filter(|job| job.start_ms <= at && at <= job.end_ms)
        .map(|job| job.end_ms)
        .max()
}

/// What ARC knows about the use of one image or volume.
struct Evidence<'a> {
    history: History,
    container_last: Option<u64>,
    /// Engine times (creation, last tag) a Job window may contain.
    touched: &'a [Option<u64>],
    /// The end of a Job window whose engine events ran this resource.
    job_use: Option<u64>,
}

/// The latest evidence and its label; ARC's first observation is the floor.
fn last_use(evidence: Evidence<'_>, jobs: &[JobWindow]) -> (u64, &'static str) {
    let Evidence {
        history,
        container_last,
        touched,
        job_use,
    } = evidence;
    let mut best = (history.first_observed_ms, wire::EVIDENCE_FIRST_OBSERVED);
    let job = touched
        .iter()
        .flatten()
        .filter_map(|at| window_end(jobs, *at))
        .chain(job_use)
        .max();
    for (at, label) in [
        (history.last_active_ms, wire::EVIDENCE_CONTAINER_HISTORY),
        (container_last, wire::EVIDENCE_CONTAINER_HISTORY),
        (job, wire::EVIDENCE_ARC_JOB),
    ] {
        if let Some(at) = at.filter(|at| *at > best.0) {
            best = (at, label);
        }
    }
    best
}

fn old(last: u64, days: u64, now: u64) -> bool {
    now.saturating_sub(last) >= days * DAY_MS
}

/// Every candidate of one pass with its protection, if any. `history` is
/// keyed by (resource type, identity); a resource ARC has not seen before
/// is first observed `now`.
pub(crate) fn decide(
    inventory: &Inventory,
    history: &BTreeMap<(String, String), History>,
    jobs: &[JobWindow],
    named_volumes: bool,
    now: u64,
) -> Vec<Decision> {
    let facts = Facts::new(&inventory.containers);
    let seen = |resource: &str, identity: &str| {
        history
            .get(&(resource.to_owned(), identity.to_owned()))
            .copied()
            .unwrap_or(History {
                first_observed_ms: now,
                last_active_ms: None,
            })
    };
    let mut decisions = Vec::new();
    for c in &inventory.containers {
        if !matches!(c.status.as_str(), "exited" | "created" | "dead") || c.running {
            continue;
        }
        let Some(last) = c.last_ms() else { continue };
        if !old(last, wire::CONTAINER_DAYS, now) {
            continue;
        }
        let protect = facts.exclusion("", &c.labels, c.project());
        decisions.push(Decision {
            resource_type: wire::RESOURCE_CONTAINER,
            identity: c.id.clone(),
            reference: c.id.clone(),
            fingerprint: c.created.clone(),
            class: wire::CLASS_CONTAINER,
            display: format!("container {}", short(&c.id)),
            last_use_ms: Some(last),
            evidence: wire::EVIDENCE_CONTAINER_STATE,
            estimated: false,
            bytes: c.size,
            protection: protect,
            origin: Origin::Engine,
        });
    }
    for image in &inventory.images {
        let key = image_key(&image.id);
        let (last, evidence) = last_use(
            Evidence {
                history: seen(wire::RESOURCE_IMAGE, &image.id),
                container_last: facts.container_last.get(&key).copied(),
                touched: &[image.created_ms, image.tagged_ms],
                job_use: super::job_events::image_use(&inventory.run_uses, &image.id, &image.tags),
            },
            jobs,
        );
        if !image.dangling() && !old(last, wire::IMAGE_DAYS, now) {
            continue;
        }
        let protect = facts.exclusion(&key, &image.labels, None);
        decisions.push(Decision {
            resource_type: wire::RESOURCE_IMAGE,
            identity: image.id.clone(),
            reference: image.id.clone(),
            fingerprint: image.created.clone(),
            class: wire::CLASS_IMAGE,
            display: format!("image {}", short(&image.id)),
            last_use_ms: Some(last),
            evidence,
            estimated: true,
            bytes: image.size,
            protection: protect,
            origin: Origin::Engine,
        });
    }
    for volume in &inventory.volumes {
        let key = volume_key(&volume.name);
        let (last, evidence) = last_use(
            Evidence {
                history: seen(wire::RESOURCE_VOLUME, &volume.identity()),
                container_last: facts.container_last.get(&key).copied(),
                touched: &[volume.created_ms],
                job_use: None,
            },
            jobs,
        );
        if !old(last, wire::VOLUME_DAYS, now) {
            continue;
        }
        let anonymous = volume.anonymous();
        let protect = facts
            .exclusion(
                &key,
                &volume.labels,
                volume.labels.get(COMPOSE_LABEL).map(String::as_str),
            )
            .or((!anonymous && !named_volumes).then_some(wire::PROTECTION_NAMED_VOLUME));
        decisions.push(Decision {
            resource_type: wire::RESOURCE_VOLUME,
            identity: volume.identity(),
            reference: volume.name.clone(),
            fingerprint: volume.created.clone(),
            class: if anonymous {
                wire::CLASS_ANONYMOUS_VOLUME
            } else {
                wire::CLASS_NAMED_VOLUME
            },
            display: if anonymous {
                format!("volume {}", short(&volume.name))
            } else {
                format!("volume {}", volume.name)
            },
            last_use_ms: Some(last),
            evidence,
            estimated: true,
            bytes: volume.size,
            protection: protect,
            origin: Origin::Engine,
        });
    }
    decisions
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
