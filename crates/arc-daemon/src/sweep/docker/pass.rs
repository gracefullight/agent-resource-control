//! One Docker Sweep pass through the shared GC ledger (SRS 12.11, 12.15).
//!
//! DISCOVERED (every candidate, with its estimated last use and bytes) ->
//! protected, or ELIGIBLE -> CLAIMED (gate: Governor, `sweeper.enabled`,
//! `sweeper.scan_only`) -> REVALIDATED after a fresh `inspect` of the
//! resource and a fresh container snapshot -> DELETING (gate and
//! `sweeper.docker` re-read) -> one individual `rm`, `rmi` or `volume rm`
//! -> VERIFIED with the reclaimed bytes, or FAILED. Engine calls never run
//! inside a database closure.
//!
//! Headless-Sweeper contract: this file holds the pass orchestration and
//! the recording of discoveries (headless lane); [`delete`], [`prune`] and
//! [`recover`] hold every destructive step (global-OFF lane).
use super::{
    inventory,
    plan::{self, Decision, Facts},
    store,
};
use crate::{
    db_worker::DbClient,
    sweep::{
        db, maintenance,
        scan::{Attempt, Mode},
    },
};
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::{docker as wire, RunResult, SweepKind, ERROR_UNAVAILABLE},
};
use arc_storage::{
    gc_ledger::{
        self as ledger,
        observation::{self, Member, Scope},
        Candidate, Claim, Discovery, LedgerRow,
    },
    jobs::JobResult,
    sweep_switch::{self, Gate},
};
use rusqlite::Connection;
use std::{path::Path, time::Instant};

mod artifact_volumes;
mod artifacts;
mod build_cache;
mod delete;
mod prune;
mod recover;

use delete::{delete, error, fail};

fn now() -> u64 {
    crate::db_worker::jobs::now()
}

struct Ctx<'a> {
    client: &'a DbClient,
    executable: &'a Path,
    deadline: Instant,
    background: bool,
}
impl Ctx<'_> {
    async fn store<T: Send + 'static>(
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

fn gate_reason(gate: Gate) -> &'static str {
    match gate {
        Gate::Allowed => "allowed",
        Gate::GovernorOff => "governor off",
        Gate::SweeperOff => wire::GATE_SWEEPER_OFF,
        Gate::ScanOnly => "scan only",
    }
}

fn candidate(d: &Decision) -> Candidate {
    let (level, evidence, reason) = match &d.origin {
        plan::Origin::Engine => (
            store::OWNERSHIP_LEVEL,
            "sweeper.docker on a local engine".to_owned(),
            format!("unused {}", d.class),
        ),
        plan::Origin::ArcCreated { job_id } => (
            arc_ipc::sweep::birth::LEVEL_ATTESTED,
            format!("ARC Job {job_id}: its --cidfile id and inspect Created in the Job window"),
            format!("{} of an ended ARC Job", d.class),
        ),
        plan::Origin::Inferred => (
            "INFERRED",
            "created inside an ARC docker run Job window only".to_owned(),
            format!("unproven {}", d.class),
        ),
    };
    Candidate {
        kind: SweepKind::Docker,
        resource_type: d.resource_type.into(),
        resource_identity: d.identity.clone(),
        canonical_path: Some(d.reference.clone()),
        canonical_file_identity: Some(d.fingerprint.clone()),
        ownership_level: level.into(),
        ownership_evidence: evidence,
        gc_reason: reason,
        catalogue_class: d.class.into(),
        masked_path: d.display.clone(),
        last_activity_at_ms: d.last_use_ms,
        last_activity_evidence: d.evidence.into(),
        estimated: d.estimated,
        estimated_bytes: d.bytes,
    }
}

/// The closed scan gate, if any: the Governor and `sweeper.enabled`
/// (`Gate::allows_scan`), then `sweeper.docker`. Read under the caller's
/// pass lock, before the compatibility check and again before discovery,
/// so a closed switch never starts a Docker command.
pub(crate) async fn closed(
    client: &DbClient,
    deadline: Instant,
    background: bool,
) -> Result<Option<&'static str>, &'static str> {
    let read = |c: &mut Connection| {
        Ok((
            sweep_switch::gate(c)?,
            sweep_switch::enabled(c, Key::SweeperDocker)?,
        ))
    };
    let (gate, docker_on) = if background {
        maintenance(client, deadline, read).await?
    } else {
        db(client, deadline, read).await?
    }
    .map_err(|error: arc_storage::jobs::JobError| error.code())?;
    Ok(if !gate.allows_scan() {
        Some(gate_reason(gate))
    } else if !docker_on {
        Some(wire::GATE_SWITCH_OFF)
    } else {
        None
    })
}

/// A request-local scan whose engine inventory read failed.
const READ_FAILED: &str = "docker read failed";

/// One pass on a compatible local engine. A completed discovery publishes
/// the Docker observation before any delete; [`Mode::Scan`] stops there
/// (no recovery, claim, delete or prune).
pub(crate) async fn pass(
    client: &DbClient,
    executable: &Path,
    deadline: Instant,
    background: bool,
    mode: Mode,
) -> Result<(RunResult, Attempt), &'static str> {
    let ctx = Ctx {
        client,
        executable,
        deadline,
        background,
    };
    let mut result = RunResult::default();
    if let Some(reason) = closed(client, deadline, background).await? {
        result.gate = Some(reason.into());
        return Ok((result, Attempt::Skipped(reason)));
    }
    if mode == Mode::Sweep {
        recover::recover(&ctx, &mut result).await?;
    }
    let mut inventory = match inventory::read(executable).await {
        Ok(inventory) => inventory,
        Err(_) if mode == Mode::Scan => return Ok((result, Attempt::Unavailable(READ_FAILED))),
        Err(_) => return Err(ERROR_UNAVAILABLE),
    };
    let started = now();
    let snapshot = inventory.clone();
    let (histories, jobs) = ctx
        .store(move |c| store::read(c, &snapshot, started))
        .await?;
    inventory.run_uses = super::job_events::run_uses(executable, &jobs).await;
    let named = ctx
        .store(|c| sweep_switch::enabled(c, Key::SweeperDockerNamedVolumes))
        .await?;
    let origins = artifacts::capture(&ctx, &inventory, started).await?;
    let mut decisions = plan::decide(&inventory, &histories, &jobs, named, started);
    artifacts::apply(&mut decisions, &inventory, &origins);
    let snapshot = inventory.clone();
    let (claimed, counts, cache) = ctx
        .store(move |c| record(c, &decisions, &snapshot, started, mode))
        .await?;
    let observed = Attempt::Observed { repositories: 0 };
    if mode == Mode::Scan {
        return Ok((result, observed));
    }
    result.candidates += counts.0;
    result.protected += counts.1;
    result.scan_only |= counts.2;
    if !claimed.is_empty() {
        match inventory::containers(executable).await {
            Ok(fresh) => {
                let facts = Facts::new(&fresh);
                for row in claimed {
                    delete(&ctx, &facts, row, false, &mut result).await?;
                }
            }
            Err(_) => {
                for row in claimed {
                    fail(&ctx, &row.id, error("DOCKER_READ_FAILED"), &mut result).await?;
                }
            }
        }
    }
    artifact_volumes::volumes(&ctx, &mut result).await?;
    build_cache::build_cache(&ctx, cache, &mut result).await?;
    Ok((result, observed))
}

/// The claimed rows, (candidates, protected, scan_only) and the eligible
/// BuildKit cache row.
type Recorded = (Vec<LedgerRow>, (u64, u64, bool), Option<String>);

/// Record every decision and the BuildKit cache, publish the observation and
/// (in [`Mode::Sweep`]) claim the unprotected decisions, in one transaction.
fn record(
    c: &mut Connection,
    decisions: &[Decision],
    inventory: &inventory::Inventory,
    now: u64,
    mode: Mode,
) -> JobResult<Recorded> {
    let tx = c.transaction()?;
    let named_on = sweep_switch::enabled(&tx, Key::SweeperDockerNamedVolumes)?;
    let (mut claimed, mut candidates, mut protected, mut scan_only) = (Vec::new(), 0, 0, false);
    let mut members = Vec::new();
    for d in decisions {
        candidates += 1;
        let candidate = candidate(d);
        // An interrupted delete keeps the identity it recorded for recovery.
        let current = ledger::find(&tx, &candidate.resource_type, &candidate.resource_identity)?;
        if current.is_some_and(|row| row.state.in_flight()) {
            continue;
        }
        let row = match ledger::discover(&tx, &candidate, now)? {
            Discovery::Found(row) | Discovery::Refreshed(row) => row,
            _ => continue,
        };
        let named_off = d.class == wire::CLASS_NAMED_VOLUME && !named_on;
        let protection = d
            .protection
            .or(named_off.then_some(wire::PROTECTION_NAMED_VOLUME));
        if let Some(reason) = protection {
            let row = ledger::protect(&tx, &row.id, reason, now)?;
            members.extend(Member::frozen(&row));
            protected += 1;
            continue;
        }
        if !ledger::eligible(&tx, &row.id, now)? {
            continue;
        }
        members.extend(ledger::get(&tx, &row.id)?.as_ref().and_then(Member::frozen));
        if mode == Mode::Scan {
            continue;
        }
        match ledger::claim(&tx, &row.id, now)? {
            Claim::Claimed => claimed.extend(ledger::get(&tx, &row.id)?),
            Claim::Gated(Gate::ScanOnly) => scan_only = true,
            Claim::Gated(_) | Claim::Lost => {}
        }
    }
    let cache = build_cache::record(&tx, now)?;
    members.extend(cache.as_ref().and_then(Member::frozen));
    store::observe(&tx, inventory, now)?;
    observation::publish(&tx, Scope::Docker, &members, now)?;
    tx.commit()?;
    let cache = cache.map(|row| row.id);
    Ok((claimed, (candidates, protected, scan_only), cache))
}
