//! The destructive half of a Worktree pass and its restart verifier.
//!
//! A CLAIMED row reaches the `worktree-delete` start barrier, then the
//! shared safety validator ([`crate::sweep::safety::validate`]) re-runs
//! every check on current state immediately before the effect: the
//! canonical identity (no symlink, same device and inode, its `.git`
//! marker present), a fresh `git worktree list` entry through the
//! configured `git` bounded by the internal tool timeout, no process cwd or
//! open file inside; then the entry is still linked and unlocked and, on the
//! writer, the owned gate, the owner session and every other lease hold. A
//! crashed or timed-out `git`, an unreadable path or a missing identity ends
//! the row FAILED with the validator's code and keeps the Worktree; each
//! attempt's decision is recorded through `gc_ledger::outcomes`.
//! Only then REVALIDATED -> DELETING, a start permit after the committed
//! Governor switch, one last identity check, and one
//! `git worktree remove --force <path>`. VERIFIED needs the directory and
//! its list entry gone; the reclaimed allocated bytes are measured before
//! and after. Any failed check ends FAILED with its protection reason.
//!
//! [`recover`] is the kind's restart verifier: an interrupted claim fails
//! (`INTERRUPTED`), each DELETING row gets a verdict read off the writer
//! (gone: VERIFIED; another object: protected `path changed`; same object:
//! the removal is resumed).
use super::{
    facts,
    pass::{blocking, now, Claimed, Ctx},
    store, KIND,
};
use crate::sweep::{
    owned::{gate, OwnedGate},
    project::identity::NodeState,
    safety::{self, Outcome, Subject},
    start_guard::{self, Point},
};
use arc_ipc::sweep::{owned as reasons, GcState, RunResult, SweepKind};
use arc_storage::{
    gc_ledger::{
        self as ledger,
        outcomes::{self, Measured},
        Claim, DeletingVerifier, Failure, LedgerRow, RecoveryVerdict,
    },
    jobs::JobError,
    sweep_switch::Gate,
};
use std::{
    cell::Cell,
    collections::HashMap,
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

const REMOVE_TIMEOUT: Duration = Duration::from_secs(300);

fn error(code: &str) -> Failure {
    Failure::Error {
        code: code.into(),
        reclaimed_bytes: None,
    }
}

async fn fail(
    ctx: &Ctx<'_>,
    id: &str,
    failure: Failure,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    let id = id.to_owned();
    match failure {
        Failure::Protected(reason) => {
            result.protected += 1;
            ctx.store(move |c| outcomes::skipped_protected(c, &id, &reason, now()).map(|_| ()))
                .await
        }
        Failure::Error {
            code,
            reclaimed_bytes,
        } => {
            result.failed += 1;
            let partial = reclaimed_bytes.map(|bytes| Measured {
                before_allocated: bytes,
                after_allocated: 0,
            });
            ctx.store(move |c| outcomes::failed(c, &id, &code, partial, now()).map(|_| ()))
                .await
        }
    }
}

/// The off-writer half of the revalidation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Checked {
    /// Every check passed; the measured allocated bytes before the delete.
    Proceed(u64),
    Protected(&'static str),
    Failed(&'static str),
}

/// The Worktree's identity now, for the validator: its `device:inode` at
/// the canonical path (another object is returned as is, so the validator
/// cancels), then, for the recorded object, its `.git` marker and its entry
/// in a fresh, bounded `git worktree list` of the repository (kept in
/// `listed`).
fn read_identity(
    git: &super::git::Git,
    path: &Path,
    recorded: Option<&str>,
    main: &Path,
    listed: &Cell<Option<(bool, bool)>>,
) -> io::Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    let Some(identity) = facts::file_identity(path) else {
        return Ok(None);
    };
    if recorded != Some(identity.as_str()) {
        return Ok(Some(identity));
    }
    let marker = fs::symlink_metadata(path.join(".git"))?;
    if !marker.file_type().is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let entries = git
        .list(main, safety::tool_deadline())
        .map_err(safety::tool_error)?;
    let Some(entry) = entries
        .iter()
        .find(|e| facts::canonical_entry(&e.path).as_deref() == Some(path))
    else {
        return Ok(None);
    };
    listed.set(Some((entry.main, entry.locked)));
    Ok(Some(identity))
}

/// The off-writer half of the revalidation: the shared validator, then the
/// Worktree's own conditions and the measured bytes.
fn check(git: &super::git::Git, row: &LedgerRow, main: &Path) -> Checked {
    let Some(path) = row.canonical_path.as_deref().map(Path::new) else {
        return Checked::Failed(reasons::ERROR_VALIDATOR_IDENTITY_MISSING);
    };
    let listed = Cell::new(None);
    let recorded = row.canonical_file_identity.as_deref();
    let read = || read_identity(git, path, recorded, main, &listed);
    match safety::validate(&Subject {
        kind: KIND,
        row,
        path: Some(path),
        read_identity: &read,
    }) {
        Outcome::Proceed => {}
        Outcome::Protected(reason) => return Checked::Protected(reason),
        Outcome::Failed(code) => return Checked::Failed(code),
    }
    match listed.get() {
        Some((true, _)) => Checked::Protected(reasons::PROTECTION_MAIN_WORKTREE),
        Some((_, true)) => Checked::Protected(reasons::PROTECTION_LOCKED),
        None => Checked::Protected(reasons::PROTECTION_PATH_CHANGED),
        Some((false, false)) => {
            let deadline = Instant::now() + REMOVE_TIMEOUT;
            let admin = facts::admin_dir(path);
            Checked::Proceed(facts::reclaimable(path, admin.as_deref(), deadline).0)
        }
    }
}

fn gate_reason(gate: Gate) -> &'static str {
    match gate {
        Gate::GovernorOff | Gate::Allowed => "governor off",
        Gate::SweeperOff => "sweeper off",
        Gate::ScanOnly => "scan only",
    }
}

/// The writer half of the revalidation and the move to DELETING.
fn transition(
    c: &mut rusqlite::Connection,
    row: &LedgerRow,
    resumed: bool,
) -> Result<Result<(), Option<&'static str>>, JobError> {
    let tx = c.transaction()?;
    start_guard::load(&tx);
    let at = now();
    let stop = match gate(&tx, KIND)? {
        OwnedGate::Allowed => None,
        OwnedGate::RecordOnly(reason) | OwnedGate::Closed(reason) => Some(reason),
    };
    let birth = store::owned(&tx)?
        .into_iter()
        .find(|b| b.resource_identity == row.resource_identity);
    let stop = stop.or(match &birth {
        None => Some(reasons::PROTECTION_OWNERSHIP_UNVERIFIED),
        Some(b) => {
            let references = store::references(&tx, b, at)?;
            if references.owner_active {
                Some(reasons::PROTECTION_OWNER_SESSION_ACTIVE)
            } else if references.others > 0 {
                Some(reasons::PROTECTION_SHARED_LEASE)
            } else {
                None
            }
        }
    });
    let expected = if resumed {
        GcState::Deleting
    } else {
        GcState::Claimed
    };
    let current = ledger::get(&tx, &row.id)?.map(|row| row.state);
    let outcome = if current != Some(expected) {
        Err(None)
    } else if let Some(reason) = stop {
        Err(Some(reason))
    } else if !outcomes::revalidation(&tx, &row.id, outcomes::next_attempt(&tx, &row.id)?, at)? {
        Err(None)
    } else if resumed {
        Ok(())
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

/// Remove one claimed (or, after a restart, DELETING) Worktree.
pub(super) async fn delete(
    ctx: &Ctx<'_>,
    target: Claimed,
    resumed: bool,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    let Claimed { row, main } = target;
    if !resumed && start_guard::wait(Point::WorktreeDelete).await.is_err() {
        return fail(ctx, &row.id, error("BARRIER_FAILED"), result).await;
    }
    let git = ctx.git.clone();
    let (checked_row, m) = (row.clone(), main.clone());
    let before = match blocking(move || check(&git, &checked_row, &m)).await? {
        Checked::Proceed(bytes) => bytes,
        Checked::Protected(reason) => {
            return fail(ctx, &row.id, Failure::Protected(reason.into()), result).await
        }
        Checked::Failed(code) => return fail(ctx, &row.id, error(code), result).await,
    };
    let (Some(path), Some(identity)) = (
        row.canonical_path.clone(),
        row.canonical_file_identity.clone(),
    ) else {
        return fail(
            ctx,
            &row.id,
            error(reasons::ERROR_VALIDATOR_IDENTITY_MISSING),
            result,
        )
        .await;
    };
    let shared = row.clone();
    match ctx.store(move |c| transition(c, &shared, resumed)).await? {
        Ok(()) => {}
        Err(None) => return Ok(()),
        Err(Some(reason)) => {
            return fail(ctx, &row.id, Failure::Protected(reason.into()), result).await
        }
    }
    let git = ctx.git.clone();
    let (p, i, m) = (path.clone(), identity.clone(), main.clone());
    let removed = blocking(move || {
        // The start follows the committed Governor master switch.
        let Some(_permit) = start_guard::begin() else {
            return Err(Some("governor off"));
        };
        if facts::state(&p, &i) != NodeState::Same {
            return Err(Some(reasons::PROTECTION_PATH_CHANGED));
        }
        let admin = facts::admin_dir(Path::new(&p));
        let outcome = git.remove(&m, Path::new(&p), Instant::now() + REMOVE_TIMEOUT);
        Ok((outcome, admin))
    })
    .await?;
    let (outcome, admin) = match removed {
        Ok(done) => done,
        Err(reason) => {
            let reason = reason.unwrap_or(reasons::PROTECTION_PATH_CHANGED);
            return fail(ctx, &row.id, Failure::Protected(reason.into()), result).await;
        }
    };
    let git = ctx.git.clone();
    let verified =
        blocking(move || verify(&git, &path, &identity, admin.as_deref(), &main, before)).await?;
    match (outcome, verified) {
        (_, Ok(measured)) => {
            result.deleted += 1;
            result.reclaimed_bytes = result.reclaimed_bytes.saturating_add(measured.reclaimed());
            let id = row.id.clone();
            ctx.store(move |c| outcomes::reclaimed(c, &id, measured, now()).map(|_| ()))
                .await
        }
        (outcome, Err(measured)) => {
            result.failed += 1;
            let code = outcome.err().unwrap_or("WORKTREE_NOT_REMOVED");
            let partial = (measured.reclaimed() > 0).then_some(measured);
            let id = row.id.clone();
            ctx.store(move |c| outcomes::failed(c, &id, code, partial, now()).map(|_| ()))
                .await
        }
    }
}

/// After the removal: the directory gone (its parent unchanged) and no list
/// entry left. `Ok` carries the measured before/after allocated bytes,
/// `Err` those of a partial removal.
fn verify(
    git: &super::git::Git,
    path: &str,
    identity: &str,
    admin: Option<&Path>,
    main: &Path,
    before: u64,
) -> Result<Measured, Measured> {
    let deadline = Instant::now() + REMOVE_TIMEOUT;
    let after = facts::reclaimable(Path::new(path), admin, deadline).0;
    let reclaimed = Measured {
        before_allocated: before,
        after_allocated: after,
    };
    let gone = facts::state(path, identity) == NodeState::Gone;
    // An unreadable list counts as still listed.
    let listed = git.list(main, deadline).map_or(true, |entries| {
        entries
            .iter()
            .any(|e| facts::canonical_entry(&e.path).as_deref() == Some(Path::new(path)))
    });
    if gone && !listed {
        Ok(reclaimed)
    } else {
        Err(reclaimed)
    }
}

/// The restart verdicts, read off the writer.
struct Verdicts(HashMap<String, RecoveryVerdict>);

impl DeletingVerifier for Verdicts {
    fn kind(&self) -> SweepKind {
        KIND
    }
    fn verify(&self, row: &LedgerRow) -> RecoveryVerdict {
        self.0
            .get(&row.id)
            .cloned()
            .unwrap_or_else(|| RecoveryVerdict::Failed("VERDICT_MISSING".into()))
    }
}

/// One DELETING row after a restart: gone is reclaimed (the bytes measured
/// at scan, the last reading), another object is never touched, the same
/// object is removed again.
pub(super) fn verdict(row: &LedgerRow) -> RecoveryVerdict {
    let (Some(path), Some(identity)) = (&row.canonical_path, &row.canonical_file_identity) else {
        return RecoveryVerdict::Failed("IDENTITY_UNREADABLE".into());
    };
    if facts::node(path, identity).is_none() {
        return RecoveryVerdict::Failed("IDENTITY_UNREADABLE".into());
    }
    match facts::state(path, identity) {
        NodeState::Gone => RecoveryVerdict::Deleted {
            reclaimed_bytes: row.estimated_bytes.unwrap_or(0),
        },
        NodeState::Changed => RecoveryVerdict::IdentityChanged,
        NodeState::Same => RecoveryVerdict::Resume,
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
    let verdicts = blocking(move || {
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
        let path = row.canonical_path.clone().unwrap_or_default();
        let git = ctx.git.clone();
        let main = blocking(move || {
            let entries = git
                .list(Path::new(&path), Instant::now() + REMOVE_TIMEOUT)
                .ok()?;
            let main = entries.into_iter().find(|e| e.main)?.path;
            Some(facts::canonical_entry(&main).unwrap_or(main))
        })
        .await?;
        match main {
            Some(main) => delete(ctx, Claimed { row, main }, true, result).await?,
            None => fail(ctx, &row.id, error("GIT_LIST_FAILED"), result).await?,
        }
    }
    Ok(())
}
