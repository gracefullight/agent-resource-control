//! One Worktree Janitor pass through the shared GC ledger (SRS 12.9, 12.11).
//!
//! Discovery lists, through the configured `git`, every worktree of each
//! repository an agent-born Worktree belongs to. Every listed worktree is
//! recorded (DISCOVERED) with its measured allocated bytes, then protected
//! with the first failing condition of [`protection`] or made ELIGIBLE; in
//! [`Mode::Sweep`] with the owned gate allowing deletion, an eligible row is
//! CLAIMED in the same writer transaction and handed to [`super::remove`].
//! The main worktree and every worktree without a managed birth are always
//! protected. Dirty and untracked files are counted for display only.
use super::{
    facts,
    git::{Entry, Git, NOT_CONFIGURED},
    remove,
    store::{self, Owned, RESOURCE_TYPE},
    KIND,
};
use crate::{
    db_worker::DbClient,
    sweep::{
        db, maintenance,
        owned::{gate, OwnedGate},
        project::{identity::NodeState, inactivity::ProcessActivity},
        scan::{Attempt, Mode},
    },
};
use arc_ipc::sweep::{owned as reasons, GcState, RunResult, ERROR_UNAVAILABLE};
use arc_storage::{
    gc_ledger::{
        self as ledger,
        observation::{self, Member, Scope},
        Candidate, Claim, Discovery, LedgerRow,
    },
    jobs::JobResult,
};
use rusqlite::Connection;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Instant,
};

/// Minimum inactivity of a removable Worktree (SRS 12.9).
pub(super) const MIN_AGE_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const UNKNOWN: &str = "UNKNOWN";

pub(super) fn now() -> u64 {
    crate::db_worker::jobs::now()
}

pub(super) struct Ctx<'a> {
    pub(super) client: &'a DbClient,
    pub(super) git: Git,
    pub(super) deadline: Instant,
    pub(super) background: bool,
}

impl Ctx<'_> {
    pub(super) async fn store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> JobResult<T> + Send + 'static,
    ) -> Result<T, &'static str> {
        let result = if self.background {
            maintenance(self.client, self.deadline, work).await?
        } else {
            db(self.client, self.deadline, work).await?
        };
        result.map_err(|error| error.code())
    }
}

/// Off-writer work on the blocking pool.
pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, &'static str> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| ERROR_UNAVAILABLE)
}

/// The readings of one protection decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Inputs {
    pub(super) main: bool,
    /// A managed birth (PROVEN or ATTESTED) names this Worktree.
    pub(super) owned: bool,
    /// The canonical path still names the object recorded at birth.
    pub(super) same_identity: bool,
    pub(super) locked: bool,
    pub(super) owner_active: bool,
    pub(super) other_leases: u64,
    pub(super) cwd: bool,
    pub(super) open: bool,
    /// The newest of the tree mtime and Git activity; `None` if unproven.
    pub(super) newest_ms: Option<u64>,
    pub(super) now_ms: u64,
}

/// The first failed removal condition, or `None` when every one holds.
pub(super) fn protection(i: &Inputs) -> Option<&'static str> {
    let young = i
        .newest_ms
        .is_none_or(|newest| i.now_ms.saturating_sub(newest) < MIN_AGE_MS);
    [
        (i.main, reasons::PROTECTION_MAIN_WORKTREE),
        (!i.owned, reasons::PROTECTION_OWNERSHIP_UNVERIFIED),
        (!i.same_identity, reasons::PROTECTION_PATH_CHANGED),
        (i.locked, reasons::PROTECTION_LOCKED),
        (i.owner_active, reasons::PROTECTION_OWNER_SESSION_ACTIVE),
        (i.other_leases > 0, reasons::PROTECTION_SHARED_LEASE),
        (i.cwd, reasons::PROTECTION_ACTIVE_PROCESS),
        (i.open, reasons::PROTECTION_OPEN_FILE),
        (young, reasons::PROTECTION_TOO_RECENT),
    ]
    .into_iter()
    .find_map(|(failed, reason)| failed.then_some(reason))
}

/// One listed worktree as read off the writer.
#[derive(Debug, Clone)]
pub(super) struct Observed {
    pub(super) path: String,
    pub(super) main_path: PathBuf,
    pub(super) main: bool,
    pub(super) locked: bool,
    /// Its `device:inode` now, if it is a real directory at its path.
    pub(super) identity: Option<String>,
    pub(super) newest_ms: Option<u64>,
    pub(super) evidence: &'static str,
    pub(super) bytes: u64,
    pub(super) complete: bool,
    pub(super) dirty: Option<(u64, u64)>,
    pub(super) cwd: bool,
    pub(super) open: bool,
}

/// What one discovery read: every listed worktree, and the births whose
/// recorded object is gone or replaced (never listed through).
#[derive(Debug, Default)]
pub(super) struct Gathered {
    pub(super) observed: Vec<Observed>,
    pub(super) changed: Vec<String>,
    pub(super) repositories: u64,
}

fn observe(
    git: &Git,
    entry: &Entry,
    main_path: &Path,
    owned: &HashSet<&str>,
    activity: &ProcessActivity,
    deadline: Instant,
) -> Option<Observed> {
    let path = facts::canonical_entry(&entry.path)?;
    let text = path.to_str()?.to_owned();
    let identity = facts::file_identity(&path);
    let tree = identity
        .as_ref()
        .and_then(|_| facts::newest_mtime_ms(&path, deadline));
    let admin = facts::admin_dir(&path);
    let git_ms = admin.as_deref().and_then(facts::git_activity_ms);
    let (newest_ms, evidence) = match (tree, git_ms) {
        (Some(tree), Some(git)) if git > tree => (Some(git), "git activity"),
        (Some(tree), _) => (Some(tree), "tree mtime"),
        (None, _) => (None, "tree unreadable"),
    };
    let (bytes, complete) = facts::reclaimable(&path, admin.as_deref(), deadline);
    let linked_owned = !entry.main && owned.contains(text.as_str());
    Some(Observed {
        dirty: linked_owned.then(|| git.dirty(&path, deadline)).flatten(),
        cwd: activity.cwd_inside(&path),
        open: activity.open_inside(&path),
        path: text,
        main_path: main_path.to_path_buf(),
        main: entry.main,
        locked: entry.locked,
        identity,
        newest_ms,
        evidence,
        bytes,
        complete,
    })
}

/// Read every repository of the births (blocking).
pub(super) fn gather(git: &Git, births: &[Owned], deadline: Instant) -> Gathered {
    let activity = ProcessActivity::capture();
    let owned: HashSet<&str> = births.iter().map(|b| b.path.as_str()).collect();
    let mut gathered = Gathered::default();
    let mut mains = HashSet::new();
    let mut listed = HashSet::new();
    for birth in births {
        match facts::state(&birth.path, &birth.file_identity) {
            NodeState::Same => {}
            NodeState::Gone | NodeState::Changed => {
                gathered.changed.push(birth.resource_id.clone());
                continue;
            }
        }
        if listed.contains(&birth.path) {
            continue;
        }
        let Ok(entries) = git.list(Path::new(&birth.path), deadline) else {
            continue;
        };
        let Some(main) = entries.first().filter(|e| e.main).map(|e| e.path.clone()) else {
            continue;
        };
        let main = facts::canonical_entry(&main).unwrap_or(main);
        if !mains.insert(main.clone()) {
            continue;
        }
        gathered.repositories += 1;
        for entry in entries.iter().filter(|e| !e.prunable) {
            if let Some(seen) = observe(git, entry, &main, &owned, &activity, deadline) {
                listed.insert(seen.path.clone());
                gathered.observed.push(seen);
            }
        }
    }
    gathered
}

/// A claimed row with the repository it is removed from.
pub(super) struct Claimed {
    pub(super) row: LedgerRow,
    pub(super) main: PathBuf,
}

#[derive(Default)]
struct Counts {
    candidates: u64,
    protected: u64,
}

fn class(seen: &Observed, birth: Option<&Owned>) -> String {
    match (seen.main, birth, seen.dirty) {
        (true, _, _) => "main worktree".into(),
        (false, None, _) => "linked worktree".into(),
        (false, Some(_), Some((uncommitted, untracked))) => {
            format!("{uncommitted} uncommitted, {untracked} untracked files · removed permanently")
        }
        (false, Some(_), None) => "agent worktree · removed permanently".into(),
    }
}

fn candidate(seen: &Observed, birth: Option<&Owned>, home: Option<&str>) -> Option<Candidate> {
    let (identity, file, level, evidence) = match birth {
        Some(b) => (
            b.resource_identity.clone(),
            b.file_identity.clone(),
            b.level.clone(),
            format!("managed birth via {}: git worktree add", b.source),
        ),
        None => {
            let file = seen.identity.clone()?;
            let evidence = if seen.main {
                "the repository's main worktree"
            } else {
                "no managed birth"
            };
            (
                format!("{file}@{}", seen.path),
                file,
                UNKNOWN.into(),
                evidence.into(),
            )
        }
    };
    Some(Candidate {
        kind: KIND,
        resource_type: RESOURCE_TYPE.into(),
        resource_identity: identity,
        canonical_path: Some(seen.path.clone()),
        canonical_file_identity: Some(file),
        ownership_level: level,
        ownership_evidence: evidence,
        gc_reason: "abandoned agent worktree: owner session ended, inactive 7+ days".into(),
        catalogue_class: class(seen, birth),
        masked_path: crate::sweep::project::label(&seen.path, home),
        last_activity_at_ms: seen.newest_ms,
        last_activity_evidence: seen.evidence.into(),
        estimated: !seen.complete,
        estimated_bytes: Some(seen.bytes),
    })
}

/// Record every observation and (in [`Mode::Sweep`], gate allowing) claim
/// the eligible rows, then publish the kind's observation: one transaction.
fn record(
    c: &mut Connection,
    gathered: &Gathered,
    births: &[Owned],
    mode: Mode,
    home: Option<&str>,
) -> JobResult<(Vec<Claimed>, OwnedGate, Counts)> {
    let tx = c.transaction()?;
    let gate = gate(&tx, KIND)?;
    let (at, now_ms) = (now(), crate::sweep::cadence_now_ms());
    let (mut claimed, mut members, mut counts) = (Vec::new(), Vec::new(), Counts::default());
    let mut keep = |row: &LedgerRow, protected: bool, counts: &mut Counts| {
        members.extend(Member::frozen(row));
        counts.candidates += 1;
        counts.protected += u64::from(protected);
    };
    let mut recorded = HashSet::new();
    for seen in &gathered.observed {
        let birth = births.iter().find(|b| b.path == seen.path);
        recorded.extend(birth.map(|b| b.resource_id.as_str()));
        let Some(candidate) = candidate(seen, birth, home) else {
            continue;
        };
        let current = ledger::find(&tx, RESOURCE_TYPE, &candidate.resource_identity)?;
        if current.is_some_and(|row| row.state.in_flight()) {
            continue;
        }
        let row = match ledger::discover(&tx, &candidate, at)? {
            Discovery::Found(row) | Discovery::Refreshed(row) => row,
            _ => continue,
        };
        let references = match birth {
            Some(b) if !seen.main => store::references(&tx, b, at)?,
            _ => store::References::default(),
        };
        let inputs = Inputs {
            main: seen.main,
            owned: birth.is_some(),
            same_identity: birth.is_none_or(|b| seen.identity.as_ref() == Some(&b.file_identity)),
            locked: seen.locked,
            owner_active: references.owner_active,
            other_leases: references.others,
            cwd: seen.cwd,
            open: seen.open,
            newest_ms: seen.newest_ms,
            now_ms,
        };
        if let Some(reason) = protection(&inputs) {
            keep(
                &ledger::protect(&tx, &row.id, reason, at)?,
                true,
                &mut counts,
            );
            continue;
        }
        if !ledger::eligible(&tx, &row.id, at)? {
            continue;
        }
        let Some(row) = ledger::get(&tx, &row.id)? else {
            continue;
        };
        keep(&row, false, &mut counts);
        if mode == Mode::Sweep && gate.allows_deletion() {
            if let Claim::Claimed = ledger::claim(&tx, &row.id, at)? {
                claimed.extend(ledger::get(&tx, &row.id)?.map(|row| Claimed {
                    row,
                    main: seen.main_path.clone(),
                }));
            }
        }
    }
    // A birth whose recorded object is gone or replaced no longer names it.
    for id in gathered
        .changed
        .iter()
        .filter(|id| !recorded.contains(id.as_str()))
    {
        let Some(b) = births.iter().find(|b| &b.resource_id == id) else {
            continue;
        };
        if let Some(row) = ledger::find(&tx, RESOURCE_TYPE, &b.resource_identity)? {
            if matches!(row.state, GcState::Discovered | GcState::Eligible) {
                let row = ledger::protect(&tx, &row.id, reasons::PROTECTION_PATH_CHANGED, at)?;
                keep(&row, true, &mut counts);
            }
        }
    }
    observation::publish(&tx, Scope::Owned(KIND), &members, at)?;
    tx.commit()?;
    Ok((claimed, gate, counts))
}

/// One pass. A closed gate skips discovery; an unconfigured `git` makes the
/// scope unavailable. [`Mode::Scan`] stops after recording.
pub(super) async fn pass(
    client: &DbClient,
    deadline: Instant,
    background: bool,
    mode: Mode,
) -> Result<(RunResult, Attempt), &'static str> {
    let mut result = RunResult::default();
    let read = |c: &mut Connection| gate(c, KIND);
    let opened = if background {
        maintenance(client, deadline, read).await?
    } else {
        db(client, deadline, read).await?
    }
    .map_err(|error| error.code())?;
    if let OwnedGate::Closed(reason) = opened {
        result.gate = Some(reason.into());
        return Ok((result, Attempt::Skipped(reason)));
    }
    let Some(git) = Git::from_env() else {
        result.gate = Some(NOT_CONFIGURED.into());
        return Ok((result, Attempt::Unavailable(NOT_CONFIGURED)));
    };
    let ctx = Ctx {
        client,
        git,
        deadline,
        background,
    };
    if mode == Mode::Sweep {
        remove::recover(&ctx, &mut result).await?;
    }
    let births = ctx.store(|c| store::owned(c)).await?;
    let git = ctx.git.clone();
    let shared = births.clone();
    let gathered = blocking(move || gather(&git, &shared, deadline)).await?;
    let home = crate::sweep::project::home();
    let (claimed, gate, counts) = ctx
        .store(move |c| record(c, &gathered, &births, mode, home.as_deref()))
        .await?;
    let observed = Attempt::Observed { repositories: 0 };
    if mode == Mode::Scan {
        return Ok((result, observed));
    }
    result.candidates += counts.candidates;
    result.protected += counts.protected;
    if let OwnedGate::RecordOnly(reason) = gate {
        result.scan_only = true;
        result.gate = Some(reason.into());
    }
    for target in claimed {
        remove::delete(&ctx, target, false, &mut result).await?;
    }
    Ok((result, observed))
}
