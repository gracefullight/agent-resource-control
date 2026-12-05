//! SWP-025: the anonymous volumes recorded with an ARC-created container,
//! removed after the container is gone (`docker rm <id>` first, then one
//! `docker volume rm <name>` per volume), through the same GC ledger walk
//! as every Docker resource: DISCOVERED -> protected or ELIGIBLE -> CLAIMED
//! (Governor, `sweeper.enabled`, `sweeper.scan_only`) -> REVALIDATED after a
//! fresh `volume inspect` and container snapshot -> DELETING (`sweeper.docker`
//! re-read, start permit) -> VERIFIED (Estimated size) or FAILED.
//!
//! A recorded volume is a candidate only while the engine still shows the
//! same volume (`CreatedAt` unchanged) and no container references it; the
//! 12.15 exclusions (`arc.protect=true`, a running Compose service, a
//! running or stopped container's reference) still protect it, and it is
//! retried on a later pass. A volume that is gone, or re-created under the
//! same name, is released from the record and never touched.
use super::super::{
    inventory::{self, Volume, COMPOSE_LABEL},
    plan::{short, volume_key, Decision, Facts, Origin},
};
use super::{candidate, delete::delete, now, Ctx};
use arc_ipc::sweep::{docker as wire, GcState, RunResult};
use arc_storage::{
    container_artifacts::{self as artifacts},
    gc_ledger::{self as ledger, Claim, Discovery, LedgerRow},
};
use std::collections::{HashMap, HashSet};

/// One decided volume of one artifact.
struct Pending {
    container_id: String,
    name: String,
    decision: Decision,
}

/// Decide, claim and delete the recorded volumes of every artifact whose
/// container is gone; then release what is fully handled.
pub(super) async fn volumes(ctx: &Ctx<'_>, result: &mut RunResult) -> Result<(), &'static str> {
    let tracked = ctx.store(|c| artifacts::tracked(c)).await?;
    if tracked.is_empty() {
        return Ok(());
    }
    let Ok(fresh) = inventory::containers(ctx.executable).await else {
        return Ok(());
    };
    let present: HashSet<&str> = fresh.iter().map(|c| c.id.as_str()).collect();
    let gone: Vec<_> = tracked
        .into_iter()
        .filter(|a| !present.contains(a.container_id.as_str()))
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = gone
        .iter()
        .flat_map(|a| a.volumes.iter().map(|v| v.name.clone()))
        .collect();
    let found: HashMap<String, Volume> = if names.is_empty() {
        HashMap::new()
    } else {
        match inventory::inspect(ctx.executable, &["volume", "inspect"], &names).await {
            Ok(items) => items
                .iter()
                .filter_map(Volume::from_json)
                .map(|v| (v.name.clone(), v))
                .collect(),
            Err(_) => return Ok(()),
        }
    };
    let sizes = if found.is_empty() {
        Default::default()
    } else {
        inventory::volume_sizes(ctx.executable).await
    };
    let facts = Facts::new(&fresh);
    let (mut pending, mut released) = (Vec::new(), Vec::new());
    for artifact in &gone {
        for recorded in &artifact.volumes {
            let Some(v) = found
                .get(&recorded.name)
                .filter(|v| v.created == recorded.created)
            else {
                released.push((artifact.container_id.clone(), recorded.name.clone()));
                continue;
            };
            let project = v.labels.get(COMPOSE_LABEL).map(String::as_str);
            pending.push(Pending {
                container_id: artifact.container_id.clone(),
                name: v.name.clone(),
                decision: Decision {
                    resource_type: wire::RESOURCE_VOLUME,
                    identity: v.identity(),
                    reference: v.name.clone(),
                    fingerprint: v.created.clone(),
                    class: wire::CLASS_ARC_VOLUME,
                    display: format!("volume {}", short(&v.name)),
                    last_use_ms: v.created_ms,
                    evidence: wire::EVIDENCE_ARC_JOB_ENDED,
                    estimated: true,
                    bytes: sizes.get(&v.name).copied(),
                    protection: facts.exclusion(&volume_key(&v.name), &v.labels, project),
                    origin: Origin::ArcCreated {
                        job_id: artifact.job_id.clone(),
                    },
                },
            });
        }
    }
    let decided: Vec<_> = pending
        .iter()
        .map(|p| (p.container_id.clone(), p.name.clone(), p.decision.clone()))
        .collect();
    let containers: Vec<String> = gone.iter().map(|a| a.container_id.clone()).collect();
    let gone_ids = containers.clone();
    let (claimed, protected, scan_only) = ctx
        .store(move |c| record(c, &decided, &released, &containers))
        .await?;
    result.candidates += pending.len() as u64;
    result.protected += protected;
    result.scan_only |= scan_only;
    for (_, _, row) in &claimed {
        delete(ctx, &facts, row.clone(), false, result).await?;
    }
    let handled: Vec<_> = claimed
        .into_iter()
        .map(|(container, name, row)| (container, name, row.id))
        .collect();
    ctx.store(move |c| {
        let tx = c.transaction()?;
        for (container, name, id) in &handled {
            if ledger::get(&tx, id)?.is_some_and(|row| row.state == GcState::Verified) {
                artifacts::release_volume(&tx, container, name)?;
            }
        }
        release_empty(&tx, &gone_ids)?;
        tx.commit()?;
        Ok(())
    })
    .await
}

type Recorded = (Vec<(String, String, LedgerRow)>, u64, bool);

/// Record every decision and claim the unprotected ones, in one transaction.
fn record(
    c: &mut rusqlite::Connection,
    decided: &[(String, String, Decision)],
    released: &[(String, String)],
    gone: &[String],
) -> arc_storage::jobs::JobResult<Recorded> {
    let at = now();
    let tx = c.transaction()?;
    let (mut claimed, mut protected, mut scan_only) = (Vec::new(), 0, false);
    for (container, name) in released {
        artifacts::release_volume(&tx, container, name)?;
    }
    for (container, name, d) in decided {
        let candidate = candidate(d);
        let current = ledger::find(&tx, &candidate.resource_type, &candidate.resource_identity)?;
        if current.is_some_and(|row| row.state.in_flight()) {
            continue;
        }
        let row = match ledger::discover(&tx, &candidate, at)? {
            Discovery::Found(row) | Discovery::Refreshed(row) => row,
            _ => continue,
        };
        if let Some(reason) = d.protection {
            ledger::protect(&tx, &row.id, reason, at)?;
            protected += 1;
            continue;
        }
        if !ledger::eligible(&tx, &row.id, at)? {
            continue;
        }
        match ledger::claim(&tx, &row.id, at)? {
            Claim::Claimed => {
                if let Some(row) = ledger::get(&tx, &row.id)? {
                    claimed.push((container.clone(), name.clone(), row));
                }
            }
            Claim::Gated(arc_storage::sweep_switch::Gate::ScanOnly) => scan_only = true,
            Claim::Gated(_) | Claim::Lost => {}
        }
    }
    release_empty(&tx, gone)?;
    tx.commit()?;
    Ok((claimed, protected, scan_only))
}

/// Release every artifact of `gone` (its container is no longer on the
/// engine) whose recorded volumes are all released. An artifact whose
/// container still exists stays recorded.
fn release_empty(c: &rusqlite::Connection, gone: &[String]) -> arc_storage::jobs::JobResult<()> {
    for artifact in artifacts::tracked(c)? {
        if artifact.volumes.is_empty() && gone.contains(&artifact.container_id) {
            artifacts::release(c, &artifact.container_id)?;
        }
    }
    Ok(())
}
