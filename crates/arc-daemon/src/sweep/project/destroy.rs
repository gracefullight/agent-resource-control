//! The destructive half of one root's pass (headless-Sweeper contract:
//! owned by the global-OFF lane): CLAIMED -> REVALIDATED -> DELETING ->
//! removal -> VERIFIED or FAILED for one eligible row, and the outcome
//! recording shared with restart recovery. Discovery and the pass
//! orchestration stay in [`super::pipeline`].
use super::{
    authorization::{revalidate, stop_reason},
    catalogue::Class,
    identity::GroupIdentity,
    pipeline::{blocking, gate_name},
    remove::{self, Removal},
};
use crate::db_worker::DbClient;
use arc_ipc::sweep::{project::PROTECTION_PATH_CHANGED, RunResult};
use arc_storage::{
    gc_ledger::{
        self,
        outcomes::{self, Measured},
        Claim,
    },
    sweep_switch::Gate,
};
use std::time::Instant;

/// CLAIMED -> REVALIDATED -> DELETING -> VERIFIED for one eligible row.
pub(crate) async fn delete_one(
    client: &DbClient,
    registration: &str,
    id: &str,
    deadline: Instant,
    background: bool,
    totals: &mut RunResult,
) -> Result<(), &'static str> {
    let claim_id = id.to_owned();
    let claimed = super::db_job(client, deadline, background, move |connection| {
        let now = crate::db_worker::jobs::now();
        let claim = gc_ledger::claim(connection, &claim_id, now)?;
        let row = gc_ledger::get(connection, &claim_id)?;
        Ok::<_, arc_storage::jobs::JobError>((claim, row))
    })
    .await?;
    let row = match claimed {
        (Claim::Claimed, Some(row)) => row,
        (Claim::Gated(gate), _) => {
            totals.scan_only |= gate == Gate::ScanOnly;
            totals.gate = gate_name(gate).map(Into::into);
            return Ok(());
        }
        _ => return Ok(()),
    };
    let Some(identity) = row
        .canonical_file_identity
        .as_deref()
        .and_then(GroupIdentity::decode)
    else {
        return finish(
            client,
            id,
            Outcome::Protected(PROTECTION_PATH_CHANGED),
            deadline,
            background,
            totals,
        )
        .await;
    };
    let Some(class) = Class::from_wire(&row.catalogue_class) else {
        return finish(
            client,
            id,
            Outcome::Protected(PROTECTION_PATH_CHANGED),
            deadline,
            background,
            totals,
        )
        .await;
    };
    let root = identity.root.clone();
    let prepared = match revalidate(identity, class, deadline, background).await? {
        Ok(prepared) => prepared,
        Err(reason) => {
            return finish(
                client,
                id,
                Outcome::Protected(reason),
                deadline,
                background,
                totals,
            )
            .await
        }
    };
    let _deletion = super::DELETE.lock().await;
    let start_id = id.to_owned();
    let registration = registration.to_owned();
    let started = super::db_job(client, deadline, background, move |connection| {
        // The removal's start permit follows the committed master switch.
        crate::sweep::start_guard::load(connection);
        let now = crate::db_worker::jobs::now();
        if let Some(reason) = stop_reason(connection, &root, Some(&registration), class)? {
            return Ok(Err(reason));
        }
        let attempt = outcomes::next_attempt(connection, &start_id)?;
        if !outcomes::revalidation(connection, &start_id, attempt, now)? {
            return Ok(Ok(Claim::Lost));
        }
        gc_ledger::deleting(connection, &start_id, now).map(Ok)
    })
    .await?;
    match started {
        Ok(Claim::Claimed) => {}
        Ok(Claim::Gated(gate)) => {
            totals.scan_only |= gate == Gate::ScanOnly;
            totals.gate = gate_name(gate).map(Into::into);
            let reason = gate_name(gate).unwrap_or("sweeper off");
            return finish(
                client,
                id,
                Outcome::Protected(reason),
                deadline,
                background,
                totals,
            )
            .await;
        }
        Ok(Claim::Lost) => return Ok(()),
        Err(reason) => {
            return finish(
                client,
                id,
                Outcome::Protected(reason),
                deadline,
                background,
                totals,
            )
            .await
        }
    }
    let removal = blocking(background, move || remove::remove(prepared)).await?;
    finish(
        client,
        id,
        Outcome::Removal(removal),
        deadline,
        background,
        totals,
    )
    .await
}

pub(crate) enum Outcome {
    Protected(&'static str),
    Removal(Removal),
}

/// Record the end of one claimed row: VERIFIED with measured bytes, or
/// FAILED with its protection or error.
pub(crate) async fn finish(
    client: &DbClient,
    id: &str,
    outcome: Outcome,
    deadline: Instant,
    background: bool,
    totals: &mut RunResult,
) -> Result<(), &'static str> {
    let id = id.to_owned();
    let (deleted, protected, failed, bytes) = match &outcome {
        Outcome::Removal(Removal::Removed(bytes)) => (1, 0, 0, *bytes),
        Outcome::Removal(Removal::Changed(bytes)) => (0, 1, 0, *bytes),
        Outcome::Removal(Removal::Blocked) => (0, 1, 0, 0),
        Outcome::Removal(Removal::Failed { reclaimed, .. }) => (0, 0, 1, *reclaimed),
        Outcome::Protected(_) => (0, 1, 0, 0),
    };
    super::db_job(client, deadline, background, move |connection| {
        let now = crate::db_worker::jobs::now();
        let removed = |bytes| Measured {
            before_allocated: bytes,
            after_allocated: 0,
        };
        match outcome {
            Outcome::Removal(Removal::Removed(bytes)) => {
                outcomes::reclaimed(connection, &id, removed(bytes), now).map(|_| ())
            }
            Outcome::Removal(Removal::Changed(bytes)) if bytes > 0 => {
                outcomes::failed(connection, &id, "PATH_CHANGED", Some(removed(bytes)), now)
                    .map(|_| ())
            }
            Outcome::Removal(Removal::Changed(_)) => {
                outcomes::skipped_protected(connection, &id, PROTECTION_PATH_CHANGED, now)
                    .map(|_| ())
            }
            Outcome::Removal(Removal::Failed { code, reclaimed }) => {
                let partial = (reclaimed > 0).then(|| removed(reclaimed));
                outcomes::failed(connection, &id, code, partial, now).map(|_| ())
            }
            Outcome::Removal(Removal::Blocked) => {
                outcomes::skipped_protected(connection, &id, "governor off", now).map(|_| ())
            }
            Outcome::Protected(reason) => {
                outcomes::skipped_protected(connection, &id, reason, now).map(|_| ())
            }
        }
    })
    .await?;
    totals.deleted += deleted;
    totals.protected += protected;
    totals.failed += failed;
    totals.reclaimed_bytes = totals.reclaimed_bytes.saturating_add(bytes);
    Ok(())
}
