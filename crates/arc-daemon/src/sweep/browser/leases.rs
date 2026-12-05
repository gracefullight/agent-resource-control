//! Lease reconciliation of the browser kind (NFR-021 item 2, SWP-024).
//!
//! Every ACTIVE birth lease on an agent profile or its artifacts is
//! re-read by its holder's OS identity: the wrappers of the holder's
//! running jobs and the launching sessions its births recorded
//! (`session <pid> <start> <boot>`). A holder is live while one of them is
//! verified alive with the recorded start time, or cannot be verified (fail
//! closed). A PID that is gone, or that now names a process with another
//! start time (a reused PID), is dead: its lease is released and audited
//! (`arc_storage::leases::release`), and a resource becomes eligible only
//! once every one of its leases is released.
//!
//! Probes run off the writer; the release re-reads the holder's running
//! jobs in the writer transaction and keeps the lease if a job started in
//! between. It runs on the first cadence tick after a (re)start and at the
//! start of every pass, before any decision.
use super::{
    pass::{blocking, now, Ctx, KIND},
    store::{self, Holder, ARTIFACTS, PROFILE},
};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_storage::{
    jobs::JobResult,
    leases::{self, CAUSE_EXITED, CAUSE_PID_REUSED},
};
use rusqlite::Connection;

/// One ACTIVE lease with its holder's recorded identities.
struct Held {
    lease: String,
    holder: Holder,
}

/// Why a holder is dead, or `None` while it is live.
fn dead(holder: &Holder) -> Option<&'static str> {
    if holder.active() {
        return None;
    }
    let reused = holder
        .running
        .iter()
        .chain(holder.sessions.iter().flatten())
        .any(|identity| probe_live(identity) == IdentityStatus::Mismatch);
    Some(if reused {
        CAUSE_PID_REUSED
    } else {
        CAUSE_EXITED
    })
}

fn read(c: &mut Connection) -> JobResult<Vec<Held>> {
    leases::active_birth_leases(c, KIND, &[PROFILE, ARTIFACTS])?
        .into_iter()
        .map(|lease| {
            Ok(Held {
                holder: store::holder(c, &lease.resource_id, &lease.holder)?,
                lease: lease.id,
            })
        })
        .collect()
}

/// Release the dead leases in one writer transaction; a holder with a
/// running job the probe did not see keeps its lease.
fn release(c: &mut Connection, dead: &[(Held, &'static str)]) -> JobResult<u64> {
    let tx = c.transaction()?;
    let at = now();
    let mut released = 0;
    for (held, cause) in dead {
        let running: Vec<ProcessIdentity> = store::running_of(&tx, &held.holder.key)?;
        if running.iter().any(|r| !held.holder.running.contains(r)) {
            continue;
        }
        released += u64::from(leases::release(&tx, &held.lease, KIND, cause, at)?);
    }
    tx.commit()?;
    Ok(released)
}

/// Re-read every ACTIVE birth lease of the kind and release the dead ones.
pub(super) async fn reconcile(ctx: &Ctx<'_>) -> Result<u64, &'static str> {
    let held = ctx.store(read).await?;
    if held.is_empty() {
        return Ok(0);
    }
    let dead: Vec<(Held, &'static str)> = blocking(move || {
        held.into_iter()
            .filter_map(|h| dead(&h.holder).map(|cause| (h, cause)))
            .collect()
    })
    .await?;
    if dead.is_empty() {
        return Ok(0);
    }
    ctx.store(move |c| release(c, &dead)).await
}
