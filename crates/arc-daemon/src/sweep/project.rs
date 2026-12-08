//! Lane A: User-Scoped Project Sweep (SRS 12.14, SWP-026..031).
//!
//! - Registration (`sweep.roots`): a root is stored with its canonical path
//!   and `(device, inode)`; `sweeper.project_roots` follows "at least one
//!   root" in the same transaction, with one `policy.changed` row per change.
//! - Pass: with no active root nothing is walked (AT-SWP-16). Otherwise each
//!   root is walked off the writer ([`scan`]): only directories holding
//!   `.git` are repositories, nested ones separately; non-Git folders go to
//!   the inventory only. Candidates are the catalogue ∩ `git check-ignore`,
//!   minus anything tracked; a root lockfile makes all `node_modules/` one
//!   candidate. Every inactivity condition ([`inactivity`]) is read at scan
//!   time and again just before the fd-relative delete ([`remove`]).
//! - Cadence: a background pass per due root (24 h after its last scan) on
//!   the retention schedule at thread background priority, plus
//!   `arcctl sweep run --now`. The first tick reconciles DELETING rows
//!   ([`recover`]): a changed identity is never deleted.
use super::{db, maintenance};
use crate::db_worker::DbClient;
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::{
        self as wire,
        project::{
            RootEntry, RootState, RootsRequest, RootsResult, ERROR_ROOT_INVALID,
            ERROR_ROOT_NOT_REGISTERED, ERROR_ROOT_OVERLAP, PROTECTION_INTERRUPTED, SCAN_PERIOD_MS,
        },
        RunResult,
    },
};
use arc_storage::{
    jobs::JobError,
    project_roots::{self, AddOutcome, Root},
    sweep_switch,
};
use std::{
    os::unix::fs::MetadataExt,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};

mod authorization;
// Conversation-cache contract: widened for Lane B (Cache / Artifact GC).
pub(crate) mod catalogue;
mod destroy;
mod git;
// Owned-resources contract: widened for reuse by the owned kinds' lanes.
pub(crate) mod identity;
pub(crate) mod inactivity;
mod pipeline;
// Conversation-cache contract: Lane B's background priority.
pub(crate) mod priority;
mod recover;
pub(crate) mod remove;
mod scan;

/// Walks started since daemon start (the zero-roots rule is observable).
static WALKS: AtomicU64 = AtomicU64::new(0);
/// One pass at a time; cadence skips a tick while a pass runs.
static PASS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
// A root mutation and an authorized deletion cannot overlap.
static DELETE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Set once the restart reconciliation of DELETING rows succeeded.
static RECOVERED: AtomicBool = AtomicBool::new(false);
const PASS_BUDGET: Duration = Duration::from_secs(600);

/// Conversation-cache contract: Lane B's incremental-rescan walk counter.
#[allow(dead_code)] // wave 2 (Lane B) reads it
pub(crate) fn walks_started() -> u64 {
    WALKS.load(Ordering::Acquire)
}

/// A bounded writer job; background work takes the maintenance position.
pub(super) async fn db_job<T: Send + 'static>(
    client: &DbClient,
    deadline: Instant,
    background: bool,
    work: impl FnOnce(&mut rusqlite::Connection) -> Result<T, JobError> + Send + 'static,
) -> Result<T, &'static str> {
    if background {
        maintenance(client, deadline, work).await
    } else {
        db(client, deadline, work).await
    }?
    .map_err(JobError::code)
}

fn entry(root: &Root, figures: project_roots::Figures) -> RootEntry {
    RootEntry {
        path: root.canonical_path.clone(),
        state: match root.state {
            project_roots::RootState::Active => RootState::Active,
            project_roots::RootState::Paused => RootState::Paused,
        },
        registered_at_ms: root.registered_at_ms,
        last_scan_at_ms: root.last_scan_at_ms,
        next_scan_at_ms: root.next_scan_at_ms,
        candidate_count: figures.candidates,
        protected_count: figures.protected,
        top_protection_reason: figures.top_protection_reason,
        reclaimed_bytes: figures.reclaimed_bytes,
    }
}

/// The canonical form of a requested path: the real directory for `add`;
/// for the other actions the canonical path when it still resolves, else
/// the path as given (a deleted folder can still be removed).
fn canonical(path: &str, must_exist: bool) -> Result<(String, u64, u64), &'static str> {
    match std::fs::canonicalize(path) {
        Ok(canonical) => {
            let metadata = std::fs::symlink_metadata(&canonical).map_err(|_| ERROR_ROOT_INVALID)?;
            let text = canonical
                .into_os_string()
                .into_string()
                .map_err(|_| ERROR_ROOT_INVALID)?;
            if must_exist && !metadata.is_dir() {
                return Err(ERROR_ROOT_INVALID);
            }
            Ok((text, metadata.dev(), metadata.ino()))
        }
        Err(_) if !must_exist => Ok((path.trim_end_matches('/').to_owned(), 0, 0)),
        Err(_) => Err(ERROR_ROOT_INVALID),
    }
}

/// `sweep.roots`: add, remove, pause, resume or list.
pub(crate) async fn roots(
    client: &DbClient,
    request: RootsRequest,
    deadline: Instant,
) -> Result<RootsResult, &'static str> {
    let resolved = match request.path() {
        Some(path) => {
            let path = path.to_owned();
            let must_exist = matches!(request, RootsRequest::Add { .. });
            Some(
                tokio::task::spawn_blocking(move || canonical(&path, must_exist))
                    .await
                    .map_err(|_| wire::ERROR_UNAVAILABLE)??,
            )
        }
        None => None,
    };
    let _deletion = if request.is_mutation() {
        Some(DELETE.lock().await)
    } else {
        None
    };
    let now = crate::db_worker::jobs::now();
    let outcome = db(client, deadline, move |connection| {
        let known = if request.is_mutation() && !matches!(request, RootsRequest::Add { .. }) {
            let roots = project_roots::list(connection)?;
            request.path().and_then(|path| {
                roots
                    .into_iter()
                    .find(|root| root.canonical_path == path)
                    .map(|root| root.canonical_path)
            })
        } else {
            None
        };
        let changed: Result<bool, &'static str> = match (&request, resolved) {
            (RootsRequest::List {}, _) | (_, None) => Ok(false),
            (RootsRequest::Add { .. }, Some((path, device, inode))) => {
                match project_roots::add(connection, &path, device, inode, now)? {
                    AddOutcome::Added => Ok(true),
                    AddOutcome::AlreadyRegistered => Ok(false),
                    AddOutcome::Overlap => Err(ERROR_ROOT_OVERLAP),
                }
            }
            (RootsRequest::Remove { .. }, Some((path, ..))) => {
                if project_roots::remove(connection, known.as_deref().unwrap_or(&path), now)? {
                    Ok(true)
                } else {
                    Err(ERROR_ROOT_NOT_REGISTERED)
                }
            }
            (RootsRequest::Pause { .. } | RootsRequest::Resume { .. }, Some((path, ..))) => {
                let state = if matches!(request, RootsRequest::Pause { .. }) {
                    project_roots::RootState::Paused
                } else {
                    project_roots::RootState::Active
                };
                project_roots::set_state(connection, known.as_deref().unwrap_or(&path), state, now)?
                    .ok_or(ERROR_ROOT_NOT_REGISTERED)
            }
        };
        if changed == Ok(true) {
            super::refresh_health(connection);
        }
        let roots = project_roots::list(connection)?;
        let enabled = sweep_switch::enabled(connection, Key::SweeperProjectRoots)?;
        let mut entries = Vec::with_capacity(roots.len());
        for root in &roots {
            let figures = project_roots::root_figures(connection, &root.canonical_path)?;
            entries.push(entry(root, figures));
        }
        Ok::<_, JobError>(changed.map(|changed| RootsResult {
            roots: entries,
            project_roots_enabled: enabled,
            changed,
        }))
    })
    .await?
    .map_err(JobError::code)?;
    outcome
}

/// One pass over the active roots (`background`: only the due ones). With
/// none, nothing is walked.
pub(crate) async fn pass(
    client: &DbClient,
    deadline: Instant,
    background: bool,
) -> Result<RunResult, &'static str> {
    if !RECOVERED.load(Ordering::Acquire) {
        recover(client, deadline, background).await?;
        RECOVERED.store(true, Ordering::Release);
    }
    let now = crate::db_worker::jobs::now();
    let (roots, switches) = db_job(client, deadline, background, move |connection| {
        let roots = if background {
            project_roots::due(connection, now)?
        } else {
            project_roots::active(connection)?
        };
        let switches = pipeline::Switches {
            gate: sweep_switch::gate(connection)?,
            build_artifacts: sweep_switch::enabled(connection, Key::SweeperBuildArtifacts)?,
            dependency_dirs: sweep_switch::enabled(connection, Key::SweeperDependencyDirs)?,
        };
        Ok((roots, switches))
    })
    .await?;
    if roots.is_empty() {
        return Ok(RunResult::default());
    }
    if !switches.gate.allows_scan() {
        // A master switch is OFF: nothing is walked or recorded.
        return Ok(RunResult {
            gate: pipeline::gate_name(switches.gate).map(Into::into),
            ..RunResult::default()
        });
    }
    let result = walk(client, &roots, switches, deadline, background).await;
    if result.is_err() {
        RECOVERED.store(false, Ordering::Release);
    }
    result
}

/// Walk the given roots and run the ledger pipeline; each walked root
/// records its scan time and the next due time (24 h later).
async fn walk(
    client: &DbClient,
    roots: &[Root],
    switches: pipeline::Switches,
    deadline: Instant,
    background: bool,
) -> Result<RunResult, &'static str> {
    WALKS.fetch_add(1, Ordering::AcqRel);
    let mut totals = RunResult::default();
    for root in roots {
        let mode = super::scan::Mode::Sweep;
        pipeline::root_pass(
            client,
            root,
            switches,
            mode,
            deadline,
            background,
            &mut totals,
        )
        .await?;
        let id = root.id.clone();
        db_job(client, deadline, background, move |connection| {
            let now = crate::db_worker::jobs::now();
            project_roots::mark_scanned(connection, &id, now, now.saturating_add(SCAN_PERIOD_MS))
        })
        .await?;
    }
    super::telemetry::record_outcome(client, wire::SweepKind::Project, background, Ok(totals)).await
}

/// `arcctl sweep run --now --kind project`: every active root, now.
pub(crate) async fn run_now(
    client: &DbClient,
    deadline: Instant,
) -> Result<RunResult, &'static str> {
    let _pass = PASS.lock().await;
    let kind = wire::SweepKind::Project;
    super::summary::around(client, kind, false, pass(client, deadline, false)).await
}

/// The canonical home directory used to mask paths.
pub(crate) fn home() -> Option<String> {
    pipeline::home()
}

/// A root's bounded masked display label.
pub(crate) fn label(path: &str, home: Option<&str>) -> String {
    wire::inventory::display_text(&wire::mask_path(path, home))
}

/// `sweep.scan` of every registered root under the pass lock: discovery,
/// protection and eligibility only. No recovery, claim, delete, schedule or
/// telemetry change; a paused root or a closed master switch is skipped.
pub(crate) async fn scan(
    client: &DbClient,
    deadline: Instant,
) -> Result<wire::inventory::ScanResult, &'static str> {
    use super::scan::{Attempt, Mode, Scoped, PAUSED};
    let _pass = PASS.lock().await;
    let (roots, switches) = db_job(client, deadline, false, |connection| {
        let switches = pipeline::Switches {
            gate: sweep_switch::gate(connection)?,
            build_artifacts: sweep_switch::enabled(connection, Key::SweeperBuildArtifacts)?,
            dependency_dirs: sweep_switch::enabled(connection, Key::SweeperDependencyDirs)?,
        };
        Ok((project_roots::list(connection)?, switches))
    })
    .await?;
    let home = home();
    let gate = pipeline::gate_name(switches.gate).filter(|_| !switches.gate.allows_scan());
    if roots
        .iter()
        .any(|root| root.state == project_roots::RootState::Active)
        && gate.is_none()
    {
        WALKS.fetch_add(1, Ordering::AcqRel);
    }
    let mut scoped = Vec::with_capacity(roots.len());
    let mut totals = RunResult::default();
    for root in &roots {
        let attempt = match (root.state, gate) {
            (project_roots::RootState::Paused, _) => Attempt::Skipped(PAUSED),
            (_, Some(reason)) => Attempt::Skipped(reason),
            _ => {
                let mode = Mode::Scan;
                pipeline::root_pass(client, root, switches, mode, deadline, false, &mut totals)
                    .await?
            }
        };
        scoped.push(Scoped {
            scope_id: root.id.clone(),
            label: label(&root.canonical_path, home.as_deref()),
            attempt,
        });
    }
    super::scan::finish(client, wire::SweepKind::Project, scoped, deadline).await
}

/// One retention tick: reconcile DELETING rows until that succeeded once,
/// then pass over the due roots, on its own task at background priority.
/// A busy writer or a running pass means retry on a later tick.
pub(crate) async fn cadence(client: &DbClient, _first: bool) {
    let client = client.clone();
    tokio::spawn(async move {
        let Ok(_pass) = PASS.try_lock() else {
            return;
        };
        let deadline = Instant::now() + PASS_BUDGET;
        let kind = wire::SweepKind::Project;
        let _ = super::summary::around(&client, kind, true, pass(&client, deadline, true)).await;
    });
}

/// Restart reconciliation of this lane's ledger rows: a claim interrupted
/// before deletion is released (`interrupted`); each DELETING row gets the
/// project verifier's verdict, and a row whose identity is unchanged and
/// still present is deleted to completion.
pub(crate) async fn recover(
    client: &DbClient,
    deadline: Instant,
    background: bool,
) -> Result<RunResult, &'static str> {
    let rows = db_job(client, deadline, background, |connection| {
        let now = crate::db_worker::jobs::now();
        for id in project_roots::interrupted_claims(connection)? {
            let reason = arc_storage::gc_ledger::Failure::Protected(PROTECTION_INTERRUPTED.into());
            arc_storage::gc_ledger::fail(connection, &id, &reason, now)?;
        }
        arc_storage::gc_ledger::deleting_rows(connection, wire::SweepKind::Project)
    })
    .await?;
    let verdicts = pipeline::blocking(background, move || recover::verdicts(&rows)).await?;
    let report = db_job(client, deadline, background, move |connection| {
        let now = crate::db_worker::jobs::now();
        arc_storage::gc_ledger::recover(connection, &verdicts, now)
    })
    .await?;
    let mut totals = RunResult {
        deleted: report.verified.len() as u64,
        protected: report.protected.len() as u64,
        failed: report.failed.len() as u64,
        ..RunResult::default()
    };
    for row in report.resume {
        let identity = row
            .canonical_file_identity
            .as_deref()
            .and_then(identity::GroupIdentity::decode);
        let _deletion = DELETE.lock().await;
        let outcome = match identity {
            Some(identity) => {
                let class = catalogue::Class::from_wire(&row.catalogue_class);
                match class {
                    Some(class) => {
                        authorization::resume(client, identity, class, deadline, background).await?
                    }
                    None => destroy::Outcome::Protected(wire::project::PROTECTION_PATH_CHANGED),
                }
            }
            None => destroy::Outcome::Protected(wire::project::PROTECTION_PATH_CHANGED),
        };
        destroy::finish(client, &row.id, outcome, deadline, background, &mut totals).await?;
    }
    Ok(totals)
}

#[cfg(test)]
mod tests;
