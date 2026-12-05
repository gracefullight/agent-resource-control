//! The destructive unit of a cache pass and its restart verifier.
//!
//! An ELIGIBLE row is CLAIMED (the gate read in the same transaction),
//! reaches the `cache-delete` start barrier, then is revalidated on current
//! state immediately before the effect: no process with its cwd in the scope
//! (`live build`), the frozen safety validator (recorded identity against
//! the identity read now, no cwd or open file inside), still a catalogue
//! directory, and a fresh bounded walk (`project::remove::Prepared`) that
//! finds no protected project data and no modification inside the cache
//! threshold. On the writer the owned gate and, for a shared dependency
//! cache, `sweeper.shared_cache` are re-read; then REVALIDATED
//! (`outcomes::revalidation`) and DELETING. `project::remove::remove`
//! stages the tree and purges it behind a start permit; nothing is archived
//! and nothing can be restored. VERIFIED records the measured allocated
//! bytes before and after (`outcomes::reclaimed`); every other end goes
//! through `outcomes::skipped_protected` or `outcomes::failed`.
//!
//! [`recover`] is the kind's restart verifier: an interrupted claim fails
//! (`INTERRUPTED`); each DELETING row gets a verdict read off the writer
//! (gone: VERIFIED with nothing claimed as measured; another object or
//! scope: protected `path changed`; a staged entry left: failed; the same
//! object: the removal resumes with every check above).
use super::{
    observe::{self, threshold_ms, BLOCK_BYTES},
    pass::{now, Ctx},
    store, KIND,
};
use crate::sweep::{
    internal_limits,
    owned::{gate, OwnedGate},
    project::{
        catalogue::{self, Class},
        identity::{GroupIdentity, NodeState},
        remove::{self, Prepared, Removal},
    },
    safety::{self, Outcome, Subject},
    start_guard::{self, Point},
};
use arc_ipc::sweep::{owned as reasons, project::PROTECTION_RECENTLY_MODIFIED, RunResult};
use arc_platform::footprint::{allocated_bytes, Bounds, Footprint, MAX_ENTRIES};
use arc_storage::{
    gc_ledger::{
        self as ledger,
        outcomes::{self, Measured},
        Claim, DeletingVerifier, LedgerRow, RecoveryVerdict,
    },
    jobs::JobError,
    sweep_switch::Gate,
};
use std::{
    collections::HashMap,
    fs, io,
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Duration, Instant},
};

const CHECK_BUDGET: Duration = Duration::from_secs(300);

/// Why a revalidation stopped.
enum Stop {
    Protected(&'static str),
    Failed(&'static str),
}

fn gate_reason(gate: Gate) -> &'static str {
    match gate {
        Gate::GovernorOff | Gate::Allowed => "governor off",
        Gate::SweeperOff => "sweeper off",
        Gate::ScanOnly => "scan only",
    }
}

/// Allocated bytes under `path` now; 0 when it is gone.
fn allocated(path: &Path) -> u64 {
    let bounds = Bounds {
        max_entries: MAX_ENTRIES,
        deadline: Instant::now() + CHECK_BUDGET,
    };
    match allocated_bytes(path, bounds) {
        Footprint::Complete(bytes) | Footprint::Partial(bytes) => bytes,
        Footprint::Unavailable => 0,
    }
}

/// The identity of the recorded scope and cache as read now, in the
/// ledger's encoding; `Ok(None)` when either is gone.
fn current(recorded: &GroupIdentity) -> io::Result<Option<String>> {
    let read = |path: &str| match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    let (Some(root), Some(member)) = (read(&recorded.root.path)?, read(&recorded.members[0].path)?)
    else {
        return Ok(None);
    };
    if !root.file_type().is_dir() || !member.file_type().is_dir() {
        return Ok(Some(String::new()));
    }
    let mut now = recorded.clone();
    (now.root.device, now.root.inode) = (root.dev(), root.ino());
    (now.members[0].device, now.members[0].inode) = (member.dev(), member.ino());
    Ok(Some(now.encode()))
}

/// Whether another process has its cwd inside the scope (a live build).
/// Only the working directories are read; the validator reads open files.
fn live_build(scope: &Path) -> bool {
    use arc_platform::{footprint::working_directory, process_scan};
    let own = std::process::id();
    process_scan::scan()
        .processes
        .iter()
        .filter(|process| process.identity.pid != own)
        .filter_map(|process| working_directory(&process.identity))
        .any(|cwd| cwd.starts_with(scope))
}

/// Whether the cache is still a catalogue directory of its scope.
fn catalogued(identity: &GroupIdentity) -> Option<Class> {
    let member = Path::new(&identity.members[0].path);
    let name = member.file_name()?.to_str()?;
    let siblings: Vec<String> = fs::read_dir(&identity.repository)
        .ok()?
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    catalogue::classify(name, &siblings)
}

/// The off-writer half of the revalidation: the prepared removal and the
/// measured allocated bytes before it.
fn check(row: &LedgerRow) -> Result<(Prepared, u64), Stop> {
    let identity = row
        .canonical_file_identity
        .as_deref()
        .and_then(GroupIdentity::decode)
        .filter(|identity| identity.members.len() == 1);
    let Some(identity) = identity else {
        return Err(match row.canonical_file_identity {
            None => Stop::Failed(reasons::ERROR_VALIDATOR_IDENTITY_MISSING),
            Some(_) => Stop::Protected(reasons::PROTECTION_PATH_CHANGED),
        });
    };
    if live_build(Path::new(&identity.repository)) {
        return Err(Stop::Protected(reasons::PROTECTION_LIVE_BUILD));
    }
    let member = Path::new(&identity.members[0].path).to_path_buf();
    let read = || current(&identity);
    let subject = Subject {
        kind: KIND,
        row,
        path: Some(&member),
        read_identity: &read,
    };
    match safety::validate(&subject) {
        Outcome::Proceed => {}
        Outcome::Protected(reason) => return Err(Stop::Protected(reason)),
        Outcome::Failed(code) => return Err(Stop::Failed(code)),
    }
    let Some(class) = catalogued(&identity) else {
        return Err(Stop::Protected(reasons::PROTECTION_NOT_REBUILDABLE));
    };
    let prepared = Prepared::capture(identity, Instant::now() + CHECK_BUDGET)
        .map_err(|reason| Stop::Protected(observe::reason(reason)))?;
    let limits = internal_limits::current();
    let cutoff = crate::sweep::cadence_now_ms().saturating_sub(threshold_ms(class, &limits));
    if prepared.tree_facts().newest_mtime_ms >= cutoff {
        return Err(Stop::Protected(PROTECTION_RECENTLY_MODIFIED));
    }
    Ok((prepared, allocated(&member)))
}

/// The writer half: the gate and shared switch re-read, then REVALIDATED
/// and DELETING (a resumed DELETING row only re-reads the switches).
fn transition(
    c: &mut rusqlite::Connection,
    row: &LedgerRow,
    shared: bool,
    resumed: bool,
) -> Result<Result<(), Option<&'static str>>, JobError> {
    let tx = c.transaction()?;
    start_guard::load(&tx);
    let at = now();
    let stop = match gate(&tx, KIND)? {
        OwnedGate::Allowed => None,
        OwnedGate::RecordOnly(reason) | OwnedGate::Closed(reason) => Some(reason),
    };
    let shared_off = shared && !store::switches(&tx)?.shared_cache;
    let stop = stop.or(shared_off.then_some(reasons::PROTECTION_SHARED_CACHE_OFF));
    let attempt = row.attempt_count.saturating_add(1);
    let outcome = if let Some(reason) = stop {
        Err(Some(reason))
    } else if resumed {
        Ok(())
    } else if !outcomes::revalidation(&tx, &row.id, attempt, at)? {
        Err(None)
    } else {
        match ledger::deleting(&tx, &row.id, at)? {
            Claim::Claimed => Ok(()),
            Claim::Gated(gate) => Err(Some(gate_reason(gate))),
            Claim::Lost => Err(None),
        }
    };
    tx.commit()?;
    Ok(outcome)
}

async fn protect(
    ctx: &Ctx<'_>,
    id: &str,
    reason: &'static str,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    result.protected += 1;
    let id = id.to_owned();
    ctx.store(move |c| outcomes::skipped_protected(c, &id, reason, now()).map(|_| ()))
        .await
}

async fn fail(
    ctx: &Ctx<'_>,
    id: &str,
    code: &'static str,
    partial: Option<Measured>,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    result.failed += 1;
    let id = id.to_owned();
    ctx.store(move |c| outcomes::failed(c, &id, code, partial, now()).map(|_| ()))
        .await
}

/// Revalidate, remove and record one claimed (or resumed DELETING) row;
/// returns the I/O budget entries it spent.
async fn remove_row(
    ctx: &Ctx<'_>,
    row: LedgerRow,
    shared: bool,
    resumed: bool,
    result: &mut RunResult,
) -> Result<u64, &'static str> {
    let shared_row = row.clone();
    let (prepared, before) = match ctx.blocking(move || check(&shared_row)).await? {
        Ok(checked) => checked,
        Err(Stop::Protected(reason)) => {
            return protect(ctx, &row.id, reason, result).await.map(|_| 1)
        }
        Err(Stop::Failed(code)) => return fail(ctx, &row.id, code, None, result).await.map(|_| 1),
    };
    let shared_row = row.clone();
    match ctx
        .store(move |c| transition(c, &shared_row, shared, resumed))
        .await?
    {
        Ok(()) => {}
        Err(None) => return Ok(1),
        Err(Some(reason)) => return protect(ctx, &row.id, reason, result).await.map(|_| 1),
    }
    let member = row.canonical_path.clone().unwrap_or_default();
    let (removal, after) = ctx
        .blocking(move || {
            let removal = remove::remove(prepared);
            (removal, allocated(Path::new(&member)))
        })
        .await?;
    let measured = Measured {
        before_allocated: before,
        after_allocated: after,
    };
    let spent = 1 + before / BLOCK_BYTES;
    match removal {
        Removal::Removed(_) => {
            result.deleted += 1;
            result.reclaimed_bytes = result.reclaimed_bytes.saturating_add(measured.reclaimed());
            let id = row.id.clone();
            ctx.store(move |c| outcomes::reclaimed(c, &id, measured, now()).map(|_| ()))
                .await?;
        }
        Removal::Changed(bytes) if bytes > 0 => {
            fail(ctx, &row.id, "PATH_CHANGED", Some(measured), result).await?
        }
        Removal::Changed(_) => {
            protect(ctx, &row.id, reasons::PROTECTION_PATH_CHANGED, result).await?
        }
        Removal::Blocked => protect(ctx, &row.id, "governor off", result).await?,
        Removal::Failed { code, reclaimed } => {
            let partial = (reclaimed > 0).then_some(measured);
            fail(ctx, &row.id, code, partial, result).await?
        }
    }
    Ok(spent)
}

/// One unit: claim row `id` and remove it. Returns the budget entries spent.
pub(super) async fn delete(
    ctx: &Ctx<'_>,
    id: &str,
    shared: bool,
    result: &mut RunResult,
) -> Result<u64, &'static str> {
    let claim_id = id.to_owned();
    let claimed = ctx
        .store(move |c| {
            let claim = ledger::claim(c, &claim_id, now())?;
            Ok((claim, ledger::get(c, &claim_id)?))
        })
        .await?;
    let row = match claimed {
        (Claim::Claimed, Some(row)) => row,
        (Claim::Gated(gate), _) => {
            result.scan_only |= gate == Gate::ScanOnly;
            result.gate = Some(gate_reason(gate).into());
            return Ok(1);
        }
        _ => return Ok(1),
    };
    if start_guard::wait(Point::CacheDelete).await.is_err() {
        fail(ctx, &row.id, "BARRIER_FAILED", None, result).await?;
        return Ok(1);
    }
    remove_row(ctx, row, shared, false, result).await
}

/// The restart verdicts, read off the writer.
struct Verdicts(HashMap<String, RecoveryVerdict>);

impl DeletingVerifier for Verdicts {
    fn kind(&self) -> arc_ipc::sweep::SweepKind {
        KIND
    }
    fn verify(&self, row: &LedgerRow) -> RecoveryVerdict {
        self.0
            .get(&row.id)
            .cloned()
            .unwrap_or_else(|| RecoveryVerdict::Failed("NOT_VERIFIED".into()))
    }
}

/// One DELETING row after a restart, from the filesystem now.
fn verdict(row: &LedgerRow) -> RecoveryVerdict {
    let identity = row
        .canonical_file_identity
        .as_deref()
        .and_then(GroupIdentity::decode)
        .filter(|identity| identity.members.len() == 1);
    let Some(identity) = identity else {
        return RecoveryVerdict::IdentityChanged;
    };
    let member = &identity.members[0];
    if identity.root.state() != NodeState::Same || member.device != identity.root.device {
        return RecoveryVerdict::IdentityChanged;
    }
    match remove::pending(&identity.root, member) {
        Ok(false) => {}
        Ok(true) => return RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into()),
        Err(_) => return RecoveryVerdict::Failed("STAGING_UNVERIFIED".into()),
    }
    match member.state() {
        NodeState::Same => RecoveryVerdict::Resume,
        // Removed before the restart; the amount was not measured then.
        NodeState::Gone => RecoveryVerdict::Deleted { reclaimed_bytes: 0 },
        NodeState::Changed => RecoveryVerdict::IdentityChanged,
    }
}

/// The kind's restart verifier; resumed rows are removed to completion.
pub(super) async fn recover(ctx: &Ctx<'_>, result: &mut RunResult) -> Result<(), &'static str> {
    let rows = ctx
        .store(|c| {
            let at = now();
            for id in store::interrupted(c)? {
                outcomes::failed(c, &id, "INTERRUPTED", None, at)?;
            }
            ledger::deleting_rows(c, KIND)
        })
        .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let verdicts = ctx
        .blocking(move || {
            Verdicts(
                rows.iter()
                    .map(|row| (row.id.clone(), verdict(row)))
                    .collect(),
            )
        })
        .await?;
    let report = ctx
        .store(move |c| ledger::recover(c, &verdicts, now()))
        .await?;
    result.deleted += report.verified.len() as u64;
    result.protected += report.protected.len() as u64;
    result.failed += report.failed.len() as u64;
    for row in report.resume {
        let shared = row.resource_type == store::SHARED_TYPE;
        remove_row(ctx, row, shared, true, result).await?;
    }
    Ok(())
}
