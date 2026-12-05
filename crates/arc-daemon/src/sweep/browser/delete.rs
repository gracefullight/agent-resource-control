//! The destructive half for one eligible browser profile (SRS 12.7 deletion
//! order): ELIGIBLE -> CLAIMED -> (orphan browser terminated through the
//! frozen `reaper::terminate` interface) -> fresh facts and identity
//! re-check -> REVALIDATED -> DELETING (`Point::BrowserDelete`) -> the whole
//! profile and the session's artifact directories removed -> VERIFIED with
//! the measured bytes, or FAILED with its protection or error.
use super::{
    facts::{self, Lock},
    pass::{blocking, now, Ctx, KIND},
    remove::{self, Removal},
    store,
};
use crate::sweep::{
    owned::{self, OwnedGate},
    project::identity::Node,
    start_guard::{self, Point},
};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_ipc::{
    jobs::JobId,
    reaper::Signal,
    sweep::{owned as reasons, RunResult},
};
use arc_storage::gc_ledger::{
    self as ledger,
    outcomes::{self, Measured},
    Claim, Failure,
};
use std::time::{Duration, Instant};

/// The frozen termination interface (`crate::reaper::terminate`) in every
/// daemon binary. Integration-test crates that compile `src/sweep` without
/// `src/reaper.rs` (`tests/memory_pressure.rs`, `tests/db_worker_unit.rs`)
/// cannot name it, so `cfg(test)` builds get an inert stand-in that never
/// signals (`Untracked`: the profile stays protected). The orphan path is
/// exercised against the built daemon by `arc-cli/tests/sweep_browsers.rs`.
#[cfg(not(test))]
use crate::reaper::terminate::{self, Outcome};
#[cfg(test)]
use inert::{self as terminate, Outcome};
/// One wrapper round trip.
const STEP_BUDGET: Duration = Duration::from_secs(2);
const TERM_GRACE: Duration = Duration::from_secs(5);
const KILL_GRACE: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);
const REQUEST_ATTEMPTS: u32 = 3;
const MISMATCH: &str = "WRAPPER_IDENTITY_MISMATCH";

pub(super) async fn fail(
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
            let partial = reclaimed_bytes.map(removed);
            ctx.store(move |c| outcomes::failed(c, &id, &code, partial, now()).map(|_| ()))
                .await
        }
    }
}

/// The measured amount of a removal: every removed node's allocated bytes
/// before, nothing after.
fn removed(bytes: u64) -> Measured {
    Measured {
        before_allocated: bytes,
        after_allocated: 0,
    }
}

fn protected(reason: &str) -> Failure {
    Failure::Protected(reason.into())
}

async fn gone(child: &ProcessIdentity, grace: Duration) -> bool {
    let end = Instant::now() + grace;
    loop {
        if probe_live(child) != IdentityStatus::VerifiedMatch {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Terminate an orphan browser only through its wrapper: SIGTERM, the
/// grace, then SIGKILL only if the same process survived. A refusal other
/// than an identity mismatch (a transiently unreadable identity, a child the
/// wrapper already reaped) is re-checked and the request repeated a bounded
/// number of times.
async fn terminate_orphan(job: &JobId, child: &ProcessIdentity) -> Result<(), &'static str> {
    for (signal, grace) in [(Signal::Term, TERM_GRACE), (Signal::Kill, KILL_GRACE)] {
        let mut attempts = 0;
        loop {
            attempts += 1;
            match terminate::request(job, signal, STEP_BUDGET).await {
                Outcome::Signaled | Outcome::Unconfirmed => break,
                Outcome::GloballyOff => return Err("governor off"),
                Outcome::Refused(code) if code == MISMATCH => {
                    return Err(reasons::PROTECTION_IDENTITY_CHANGED)
                }
                Outcome::Refused(_) if attempts < REQUEST_ATTEMPTS => {}
                Outcome::Refused(_) | Outcome::Unreachable(_) | Outcome::Untracked => {
                    return if gone(child, POLL).await {
                        Ok(())
                    } else {
                        Err(reasons::PROTECTION_LOCKED)
                    }
                }
            }
            if gone(child, POLL).await {
                return Ok(());
            }
        }
        if gone(child, grace).await {
            return Ok(());
        }
    }
    Err(reasons::PROTECTION_ACTIVE_PROCESS)
}

/// The gate read immediately before an effect; `Some(reason)` stops it.
async fn stopped(ctx: &Ctx<'_>) -> Result<Option<&'static str>, &'static str> {
    let gate = ctx
        .store(|c| {
            start_guard::load(c);
            owned::gate(c, KIND)
        })
        .await?;
    Ok(match gate {
        OwnedGate::Allowed => None,
        OwnedGate::RecordOnly(reason) | OwnedGate::Closed(reason) => Some(reason),
    })
}

/// Fresh facts of the claimed profile: `Ok(nodes)` when still eligible.
async fn revalidate(
    ctx: &Ctx<'_>,
    identity: String,
) -> Result<Result<(Vec<Node>, Lock), &'static str>, &'static str> {
    let snapshot = ctx
        .store(move |c| {
            Ok(store::Snapshot {
                profiles: store::profile(c, &identity)?.into_iter().collect(),
                running: store::running(c)?,
            })
        })
        .await?;
    let deadline = ctx.deadline;
    blocking(move || {
        let Some(profile) = snapshot.profiles.first() else {
            return Err(reasons::PROTECTION_PATH_CHANGED);
        };
        let home = facts::home();
        let decided = facts::decide(profile, &snapshot, home.as_deref(), deadline, false);
        if let Some(reason) = decided.protection {
            return Err(reason);
        }
        let mut nodes = vec![profile.node.clone()];
        nodes.extend(profile.artifacts.iter().cloned());
        Ok((nodes, decided.lock))
    })
    .await
}

/// Claim, revalidate and remove one ELIGIBLE row.
pub(super) async fn delete(
    ctx: &Ctx<'_>,
    id: &str,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    let claim_id = id.to_owned();
    let claimed = ctx
        .store(move |c| {
            if owned::gate(c, KIND)? != OwnedGate::Allowed {
                return Ok(None);
            }
            match ledger::claim(c, &claim_id, now())? {
                Claim::Claimed => ledger::get(c, &claim_id),
                _ => Ok(None),
            }
        })
        .await?;
    let Some(row) = claimed else {
        return Ok(());
    };
    let identity = row.resource_identity.clone();
    let lock = match revalidate(ctx, identity.clone()).await? {
        Ok((_, lock)) => lock,
        Err(reason) => return fail(ctx, id, protected(reason), result).await,
    };
    if let Lock::Orphan { job, child } = lock {
        if let Some(reason) = stopped(ctx).await? {
            return fail(ctx, id, protected(reason), result).await;
        }
        if let Err(reason) = terminate_orphan(&job, &child).await {
            return fail(ctx, id, protected(reason), result).await;
        }
    }
    // The profile's identity, leases, lock and holders are re-read after any
    // termination: a stale lock alone never authorizes the delete.
    let nodes = match revalidate(ctx, identity).await? {
        Ok((nodes, Lock::Free)) => nodes,
        Ok(_) => return fail(ctx, id, protected(reasons::PROTECTION_LOCKED), result).await,
        Err(reason) => return fail(ctx, id, protected(reason), result).await,
    };
    let start_id = id.to_owned();
    let started = ctx
        .store(move |c| {
            start_guard::load(c);
            let at = now();
            if let OwnedGate::RecordOnly(reason) | OwnedGate::Closed(reason) = owned::gate(c, KIND)?
            {
                return Ok(Err(Some(reason)));
            }
            let attempt = outcomes::next_attempt(c, &start_id)?;
            if !outcomes::revalidation(c, &start_id, attempt, at)? {
                return Ok(Err(None));
            }
            Ok(match ledger::deleting(c, &start_id, at)? {
                Claim::Claimed => Ok(()),
                Claim::Gated(_) => Err(Some("sweeper off")),
                Claim::Lost => Err(None),
            })
        })
        .await?;
    match started {
        Ok(()) => purge(ctx, id, nodes, result).await,
        Err(None) => Ok(()),
        Err(Some(reason)) => fail(ctx, id, protected(reason), result).await,
    }
}

/// DELETING -> removal of every node -> VERIFIED or FAILED. Waits at
/// `Point::BrowserDelete` first (the fixture barrier of AT-SWP-10).
pub(super) async fn purge(
    ctx: &Ctx<'_>,
    id: &str,
    nodes: Vec<Node>,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    if start_guard::wait(Point::BrowserDelete).await.is_err() {
        let failure = Failure::Error {
            code: "START_BARRIER_FAILED".into(),
            reclaimed_bytes: None,
        };
        return fail(ctx, id, failure, result).await;
    }
    let deadline = ctx.deadline;
    let removal = blocking(move || {
        let mut total = 0u64;
        for node in &nodes {
            match remove::remove(node, deadline) {
                Removal::Removed(bytes) => total = total.saturating_add(bytes),
                Removal::Protected(reason) if total == 0 => return Removal::Protected(reason),
                Removal::Protected(_) => {
                    return Removal::Failed {
                        code: "PARTIALLY_REMOVED",
                        reclaimed: total,
                    }
                }
                Removal::Failed { code, reclaimed } => {
                    return Removal::Failed {
                        code,
                        reclaimed: total.saturating_add(reclaimed),
                    }
                }
            }
        }
        Removal::Removed(total)
    })
    .await?;
    match removal {
        Removal::Removed(bytes) => {
            result.deleted += 1;
            result.reclaimed_bytes = result.reclaimed_bytes.saturating_add(bytes);
            let id = id.to_owned();
            ctx.store(move |c| outcomes::reclaimed(c, &id, removed(bytes), now()).map(|_| ()))
                .await
        }
        Removal::Protected(reason) => fail(ctx, id, protected(reason), result).await,
        Removal::Failed { code, reclaimed } => {
            result.reclaimed_bytes = result.reclaimed_bytes.saturating_add(reclaimed);
            let failure = Failure::Error {
                code: code.into(),
                reclaimed_bytes: (reclaimed > 0).then_some(reclaimed),
            };
            fail(ctx, id, failure, result).await
        }
    }
}

/// Continue a row a crash left DELETING whose nodes kept their identity.
pub(super) async fn resume(
    ctx: &Ctx<'_>,
    id: &str,
    nodes: Vec<Node>,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    match stopped(ctx).await? {
        Some(reason) => fail(ctx, id, protected(reason), result).await,
        None => purge(ctx, id, nodes, result).await,
    }
}

#[cfg(test)]
mod inert {
    use arc_ipc::{jobs::JobId, reaper::Signal};
    use std::time::Duration;

    #[allow(dead_code)] // mirrors the frozen `Outcome`
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Outcome {
        Signaled,
        Refused(&'static str),
        Unreachable(&'static str),
        Unconfirmed,
        GloballyOff,
        Untracked,
    }

    pub(crate) async fn request(_: &JobId, _: Signal, _: Duration) -> Outcome {
        Outcome::Untracked
    }
}
