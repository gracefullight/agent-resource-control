//! The destructive steps for one Docker resource (headless-Sweeper
//! contract: owned by the global-OFF lane): revalidation against the
//! engine, the REVALIDATED -> DELETING commit, the individual `rm`, `rmi` or
//! `volume rm` call and its recorded outcome.
use super::super::{
    exec::{self, ExecError, Output},
    inventory::{self, Container, Image, Volume, COMPOSE_LABEL},
    plan::{image_key, volume_key, Facts},
};
use super::{gate_reason, now, Ctx};
use crate::sweep::start_guard::Point;
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::{docker as wire, RunResult},
};
use arc_storage::{
    gc_ledger::{self as ledger, outcomes, Claim, Failure, LedgerRow},
    sweep_switch::{self, Gate},
};
use std::{path::Path, time::Duration};

const DELETE_TIMEOUT: Duration = Duration::from_secs(300);

pub(super) fn error(code: &str) -> Failure {
    Failure::Error {
        code: code.into(),
        reclaimed_bytes: None,
    }
}

pub(super) async fn fail(
    ctx: &Ctx<'_>,
    id: &str,
    failure: Failure,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    if matches!(failure, Failure::Protected(_)) {
        result.protected += 1;
    } else {
        result.failed += 1;
    }
    let id = id.to_owned();
    ctx.store(move |c| ledger::fail(c, &id, &failure, now()).map(|_| ()))
        .await
}

/// The engine's current view of one ledger resource.
pub(super) enum Current {
    Missing,
    Present {
        fingerprint: String,
        bytes: Option<u64>,
        protection: Option<&'static str>,
    },
}

pub(super) async fn current(
    executable: &Path,
    row: &LedgerRow,
    facts: Option<&Facts>,
) -> Result<Current, ExecError> {
    let reference = row.canonical_path.clone().unwrap_or_default();
    let prefix: &[&str] = match row.resource_type.as_str() {
        wire::RESOURCE_CONTAINER => &["container", "inspect", "--size"],
        wire::RESOURCE_IMAGE => &["image", "inspect"],
        wire::RESOURCE_VOLUME => &["volume", "inspect"],
        _ => return Err(ExecError::Failed),
    };
    let found = inventory::inspect(executable, prefix, &[reference]).await?;
    let Some(value) = found.first() else {
        return Ok(Current::Missing);
    };
    let none = Facts::new(&[]);
    let facts = facts.unwrap_or(&none);
    let (fingerprint, bytes, protection) = match row.resource_type.as_str() {
        wire::RESOURCE_CONTAINER => {
            let c = Container::from_json(value).ok_or(ExecError::Failed)?;
            let stopped = !c.running && matches!(c.status.as_str(), "exited" | "created" | "dead");
            let protection = facts
                .exclusion("", &c.labels, c.project())
                .or((!stopped).then_some(wire::PROTECTION_RUNNING_CONTAINER));
            (c.created, c.size, protection)
        }
        wire::RESOURCE_IMAGE => {
            let i = Image::from_json(value).ok_or(ExecError::Failed)?;
            let protection = facts.exclusion(&image_key(&i.id), &i.labels, None);
            (i.created, i.size, protection)
        }
        _ => {
            let v = Volume::from_json(value).ok_or(ExecError::Failed)?;
            let project = v.labels.get(COMPOSE_LABEL).map(String::as_str);
            let protection = facts.exclusion(&volume_key(&v.name), &v.labels, project);
            (v.created, row.estimated_bytes, protection)
        }
    };
    Ok(Current::Present {
        fingerprint,
        bytes,
        protection,
    })
}

fn delete_args(row: &LedgerRow) -> Vec<String> {
    let reference = row.canonical_path.clone().unwrap_or_default();
    let mut args: Vec<String> = match row.resource_type.as_str() {
        wire::RESOURCE_CONTAINER => vec!["rm".into()],
        wire::RESOURCE_IMAGE => vec!["rmi".into()],
        _ => vec!["volume".into(), "rm".into()],
    };
    args.push(reference);
    args
}

/// Revalidate and delete one CLAIMED row, or continue one left DELETING
/// (`resumed`). A changed identity or a new exclusion is never deleted.
pub(super) async fn delete(
    ctx: &Ctx<'_>,
    facts: &Facts,
    row: LedgerRow,
    resumed: bool,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    let (bytes, protection) = match current(ctx.executable, &row, Some(facts)).await {
        Err(_) => return fail(ctx, &row.id, error("DOCKER_INSPECT_FAILED"), result).await,
        Ok(Current::Missing) => (None, Some(arc_ipc::sweep::project::PROTECTION_PATH_CHANGED)),
        Ok(Current::Present {
            fingerprint,
            bytes,
            protection,
        }) => {
            if row.canonical_file_identity.as_deref() != Some(fingerprint.as_str()) {
                (
                    bytes,
                    Some(arc_ipc::sweep::project::PROTECTION_PATH_CHANGED),
                )
            } else {
                (bytes, protection)
            }
        }
    };
    if let Some(reason) = protection {
        return fail(ctx, &row.id, Failure::Protected(reason.into()), result).await;
    }
    let id = row.id.clone();
    let named = row.catalogue_class == wire::CLASS_NAMED_VOLUME;
    let go = ctx
        .store(move |c| {
            // The spawn's start permit follows the committed master switch.
            crate::sweep::start_guard::load(c);
            let at = now();
            let docker_on = sweep_switch::enabled(c, Key::SweeperDocker)?;
            let named_on = sweep_switch::enabled(c, Key::SweeperDockerNamedVolumes)?;
            let stop = if !docker_on {
                Some(wire::PROTECTION_SWITCH_OFF)
            } else if named && !named_on {
                Some(wire::PROTECTION_NAMED_VOLUME)
            } else {
                None
            };
            if !resumed && !outcomes::revalidation(c, &id, outcomes::next_attempt(c, &id)?, at)? {
                return Ok(Err(None));
            }
            if let Some(reason) = stop {
                return Ok(Err(Some(reason)));
            }
            let gate = if resumed {
                Some(sweep_switch::gate(c)?).filter(|g| !g.allows_deletion())
            } else {
                match ledger::deleting(c, &id, at)? {
                    Claim::Claimed => None,
                    Claim::Gated(gate) => Some(gate),
                    Claim::Lost => return Ok(Err(None)),
                }
            };
            Ok(match gate {
                Some(gate) => Err(Some(gate_reason(gate))),
                None => Ok(()),
            })
        })
        .await?;
    match go {
        Ok(()) => {}
        Err(None) => return Ok(()),
        Err(Some(reason)) => {
            return fail(ctx, &row.id, Failure::Protected(reason.into()), result).await
        }
    }
    let Some(output) = exec::run_destructive(
        ctx.executable,
        delete_args(&row),
        DELETE_TIMEOUT,
        Point::DockerDelete,
    )
    .await
    else {
        // Global OFF committed before the spawn: nothing was asked of the
        // engine. Recorded like the writer gate, so ON lets a later pass
        // rediscover it.
        let reason = gate_reason(Gate::GovernorOff);
        return fail(ctx, &row.id, Failure::Protected(reason.into()), result).await;
    };
    finish(
        ctx,
        &row.id,
        output,
        bytes.or(row.estimated_bytes).unwrap_or(0),
        result,
    )
    .await
}

pub(super) async fn finish(
    ctx: &Ctx<'_>,
    id: &str,
    output: Result<Output, ExecError>,
    bytes: u64,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    match output {
        Ok(output) if output.success => {
            result.deleted += 1;
            result.reclaimed_bytes += bytes;
            let id = id.to_owned();
            ctx.store(move |c| ledger::verified(c, &id, bytes, now()).map(|_| ()))
                .await
        }
        Ok(output) if output.no_such_object() => {
            let reason = arc_ipc::sweep::project::PROTECTION_PATH_CHANGED;
            fail(ctx, id, Failure::Protected(reason.into()), result).await
        }
        Ok(output) if output.permission_denied() => {
            fail(ctx, id, error("DOCKER_PERMISSION_DENIED"), result).await
        }
        _ => fail(ctx, id, error("DOCKER_DELETE_FAILED"), result).await,
    }
}
