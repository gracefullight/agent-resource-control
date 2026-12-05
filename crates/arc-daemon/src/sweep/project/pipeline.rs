//! One root's pass through the shared GC ledger (SRS 12.5, 12.11):
//! DISCOVERED (with estimated size) -> protected or ELIGIBLE -> CLAIMED ->
//! REVALIDATED (every condition read again just before deletion) ->
//! DELETING -> VERIFIED (measured reclaimed bytes) or FAILED. Filesystem
//! work runs on blocking threads; ledger writes are bounded writer jobs.
//!
//! Headless-Sweeper contract: this file holds discovery, recording and the
//! pass orchestration (headless lane); the claim-to-removal steps live in
//! [`super::destroy`] (global-OFF lane).
use super::{
    catalogue::Class,
    destroy::delete_one,
    identity::{GroupIdentity, Node},
    inactivity::{self, Evaluation, ProcessActivity},
    priority::Background,
    scan,
};
use crate::{
    db_worker::DbClient,
    sweep::scan::{Attempt, Mode},
};
use arc_ipc::sweep::{self as wire, RunResult, SweepKind};
use arc_storage::{
    gc_ledger::{
        self, observation,
        observation::{Member, Scope},
        Candidate, Discovery,
    },
    project_roots::{self, Root},
    sweep_switch::Gate,
};
use std::{path::PathBuf, time::Instant};

/// The switches a pass reads once at its start.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Switches {
    pub(crate) gate: Gate,
    pub(crate) build_artifacts: bool,
    pub(crate) dependency_dirs: bool,
}
impl Switches {
    fn allows(&self, class: Class) -> bool {
        match class {
            Class::BuildOutput => self.build_artifacts,
            Class::Dependency => self.dependency_dirs,
        }
    }
}

pub(crate) fn gate_name(gate: Gate) -> Option<&'static str> {
    match gate {
        Gate::Allowed => None,
        Gate::GovernorOff => Some("governor off"),
        Gate::SweeperOff => Some("sweeper off"),
        Gate::ScanOnly => Some("scan only"),
    }
}

/// Run blocking filesystem work, at background priority for cadence passes.
pub(crate) async fn blocking<T: Send + 'static>(
    background: bool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, &'static str> {
    tokio::task::spawn_blocking(move || {
        let _priority = background.then(Background::enter);
        work()
    })
    .await
    .map_err(|_| wire::ERROR_UNAVAILABLE)
}

/// The canonical home directory (like candidate paths), if any.
pub(crate) fn home() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    std::fs::canonicalize(&home)
        .unwrap_or(home.into())
        .into_os_string()
        .into_string()
        .ok()
}

/// The Activity path: the home prefix becomes `~` and only the last two
/// components are kept.
fn masked(path: &str) -> String {
    wire::mask_path(path, home().as_deref())
}

fn candidate(evaluation: &Evaluation, now: u64) -> Candidate {
    let primary = &evaluation.identity.members[0].path;
    Candidate {
        kind: SweepKind::Project,
        resource_type: evaluation.class.resource_type().into(),
        resource_identity: primary.clone(),
        canonical_path: Some(primary.clone()),
        canonical_file_identity: Some(evaluation.identity.encode()),
        ownership_level: "A/Declared".into(),
        ownership_evidence: "registered root".into(),
        gc_reason: evaluation.class.gc_reason().into(),
        catalogue_class: evaluation.class.as_str().into(),
        masked_path: format!(
            "{}/{}",
            masked(&evaluation.identity.repository).trim_end_matches('/'),
            std::path::Path::new(primary)
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .unwrap_or_default()
        ),
        last_activity_at_ms: Some(
            evaluation
                .newest_mtime_ms
                .max(evaluation.git_activity.map_or(0, |(at, _)| at)),
        ),
        last_activity_evidence: format!(
            "{} ({})",
            inactivity::evidence(evaluation, now),
            super::catalogue::VERSION
        ),
        estimated: false,
        estimated_bytes: Some(evaluation.estimated_bytes),
    }
}

/// Scan one root: the walk, Git's answers, one process snapshot and every
/// candidate's evaluation.
struct Scanned {
    /// The walk finished within the deadline and the filesystem.
    complete: bool,
    /// A Git candidate lookup (`check-ignore`, `ls-files`) failed: that
    /// repository's candidates are unknown, so the root's discovery did not
    /// complete even though the walk did.
    lookup_failed: bool,
    repositories: u64,
    inventory: Vec<PathBuf>,
    evaluations: Vec<Evaluation>,
}

fn scan_root(root: Node, now: u64, deadline: Instant) -> Scanned {
    let walk = scan::walk(std::path::Path::new(&root.path), root.device, deadline);
    let activity = ProcessActivity::capture();
    let mut evaluations = Vec::new();
    let mut lookup_failed = false;
    for repository in &walk.repositories {
        let Ok(groups) = scan::groups(repository, deadline) else {
            lookup_failed = true;
            continue;
        };
        // One repository's Git activity is the same for all its candidates.
        let git_activity = scan::git_activity(&repository.path, deadline);
        for group in groups {
            let identity = GroupIdentity {
                version: super::identity::VERSION,
                root: root.clone(),
                repository: repository.path.to_string_lossy().into_owned(),
                members: group.members,
            };
            let mut evaluation = inactivity::evaluate(
                group.class,
                identity,
                &activity,
                now,
                deadline,
                true,
                git_activity,
            );
            if !walk.complete {
                evaluation
                    .protection
                    .get_or_insert(wire::project::PROTECTION_SCAN_INCOMPLETE);
            }
            evaluations.push(evaluation);
        }
    }
    Scanned {
        complete: walk.complete,
        lookup_failed,
        repositories: walk.repositories.len() as u64,
        inventory: walk.inventory,
        evaluations,
    }
}

/// A registration paused, removed or replaced during the pass.
const REGISTRATION_CHANGED: &str = "registration changed";
/// A repository's Git candidate lookup failed: the discovery is partial.
const GIT_LOOKUP_FAILED: &str = "git lookup failed";

/// One registered root. Its identity must be unchanged since registration.
/// A complete discovery publishes the root's observation in the transaction
/// that records its candidates, before any delete. [`Mode::Scan`] stops
/// there; [`Mode::Sweep`] continues to the gated deletes.
pub(crate) async fn root_pass(
    client: &DbClient,
    root: &Root,
    switches: Switches,
    mode: Mode,
    deadline: Instant,
    background: bool,
    totals: &mut RunResult,
) -> Result<Attempt, &'static str> {
    let node = Node {
        path: root.canonical_path.clone(),
        device: root.device,
        inode: root.inode,
    };
    let now = crate::db_worker::jobs::now();
    let check = node.clone();
    let intact = blocking(background, move || {
        check.state() == super::identity::NodeState::Same
    })
    .await?;
    if !intact {
        let path = node.path;
        totals.protected += super::db_job(client, deadline, background, move |connection| {
            project_roots::protect_changed_root(connection, &path, now)
        })
        .await?;
        return Ok(Attempt::Unavailable(wire::project::PROTECTION_PATH_CHANGED));
    }
    let scanned = blocking(background, move || scan_root(node, now, deadline)).await?;
    totals.repositories += scanned.repositories;
    let repositories = scanned.repositories;
    let candidates: Vec<(Candidate, Option<&'static str>, Class)> = scanned
        .evaluations
        .iter()
        .map(|evaluation| {
            (
                candidate(evaluation, now),
                evaluation.protection,
                evaluation.class,
            )
        })
        .collect();
    let inventory = scanned.inventory;
    // Only a complete walk with every Git lookup answered publishes; any
    // other attempt keeps the last good observation.
    let unfinished = if !scanned.complete {
        Some(wire::project::PROTECTION_SCAN_INCOMPLETE)
    } else {
        scanned.lookup_failed.then_some(GIT_LOOKUP_FAILED)
    };
    let (complete, registration) = (unfinished.is_none(), root.clone());
    let recorded = super::db_job(client, deadline, background, move |connection| {
        let tx = connection.transaction()?;
        let connection = &*tx;
        let scope = Scope::Project(&registration);
        if !scope.may_publish(connection)? {
            return Ok(None);
        }
        let mut members = Vec::new();
        for folder in &inventory {
            arc_storage::project_roots::record_inventory(
                connection,
                &folder.to_string_lossy(),
                now,
            )?;
        }
        let mut rows = Vec::new();
        for (candidate, protection, class) in candidates {
            if gc_ledger::find(
                connection,
                &candidate.resource_type,
                &candidate.resource_identity,
            )?
            .is_some_and(|row| {
                matches!(
                    row.state,
                    wire::GcState::Claimed | wire::GcState::Revalidated | wire::GcState::Deleting
                )
            }) {
                continue;
            }
            let row = match gc_ledger::discover(connection, &candidate, now)? {
                Discovery::Found(row) | Discovery::Refreshed(row) => row,
                // Claimed elsewhere, backing off or exhausted: not this pass.
                _ => continue,
            };
            match protection {
                Some(reason) => {
                    let row = gc_ledger::protect(connection, &row.id, reason, now)?;
                    members.extend(Member::frozen(&row));
                    rows.push((row.id, false, class));
                }
                None => {
                    gc_ledger::eligible(connection, &row.id, now)?;
                    let frozen = gc_ledger::get(connection, &row.id)?;
                    members.extend(frozen.as_ref().and_then(Member::frozen));
                    rows.push((row.id, true, class));
                }
            }
        }
        // A partial discovery keeps the previous observation.
        if complete {
            let at = crate::db_worker::jobs::now();
            observation::publish(connection, scope, &members, at)?;
        }
        tx.commit()?;
        Ok::<_, arc_storage::jobs::JobError>(Some(rows))
    })
    .await?;
    let Some(recorded) = recorded else {
        return Ok(Attempt::Unavailable(REGISTRATION_CHANGED));
    };
    totals.candidates += recorded.len() as u64;
    totals.protected += recorded.iter().filter(|(_, eligible, _)| !eligible).count() as u64;
    let attempt = match unfinished {
        None => Attempt::Observed { repositories },
        Some(reason) => Attempt::Unavailable(reason),
    };
    if mode == Mode::Scan {
        return Ok(attempt);
    }
    if !switches.gate.allows_deletion() {
        totals.scan_only |= switches.gate == Gate::ScanOnly;
        totals.gate = gate_name(switches.gate).map(Into::into);
        return Ok(attempt);
    }
    // A class whose switch is OFF stays ELIGIBLE: only the candidate and its
    // estimated size are recorded (AT-SWP-17).
    for (id, _, _) in recorded
        .into_iter()
        .filter(|(_, eligible, class)| *eligible && switches.allows(*class))
    {
        delete_one(client, &root.id, &id, deadline, background, totals).await?;
        if totals.gate.is_some() {
            break;
        }
    }
    Ok(attempt)
}
