//! The destructive steps for the BuildKit cache (headless-Sweeper contract:
//! owned by the global-OFF lane): CLAIMED -> REVALIDATED -> DELETING on the
//! writer, then one `docker builder prune --force --filter until=` call.
use super::super::{
    exec::{self, ExecError},
    inventory,
};
use super::{
    delete::{fail, finish},
    gate_reason, now, Ctx,
};
use crate::sweep::start_guard::Point;
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::{docker as wire, RunResult},
};
use arc_storage::{
    gc_ledger::{self as ledger, outcomes, Claim, Failure},
    jobs::JobResult,
    sweep_switch::{self, Gate},
};
use rusqlite::Connection;
use std::time::Duration;

const PRUNE_TIMEOUT: Duration = Duration::from_secs(900);

/// Claim an ELIGIBLE cache row through DELETING, inside the caller's writer
/// job. Returns the row to prune, and whether the gate was `scan only`.
pub(super) fn claim(c: &Connection, id: &str, at: u64) -> JobResult<(Option<String>, bool)> {
    // The prune's start permit follows the committed master switch.
    crate::sweep::start_guard::load(c);
    match ledger::claim(c, id, at)? {
        Claim::Claimed => {}
        Claim::Gated(gate) => return Ok((None, gate == Gate::ScanOnly)),
        Claim::Lost => return Ok((None, false)),
    }
    outcomes::revalidation(c, id, outcomes::next_attempt(c, id)?, at)?;
    if !sweep_switch::enabled(c, Key::SweeperDocker)? {
        ledger::fail(
            c,
            id,
            &Failure::Protected(wire::PROTECTION_SWITCH_OFF.into()),
            at,
        )?;
        return Ok((None, false));
    }
    Ok(match ledger::deleting(c, id, at)? {
        Claim::Claimed => (Some(id.to_owned()), false),
        _ => (None, false),
    })
}

/// One `docker builder prune --force --filter until=` call; the reclaimed
/// bytes are read from its `Total reclaimed space:` line.
pub(super) async fn prune(
    ctx: &Ctx<'_>,
    id: &str,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    let args = inventory::args(&["builder", "prune", "--force", "--filter"])
        .into_iter()
        .chain([wire::build_cache_until()])
        .collect();
    let Some(output) =
        exec::run_destructive(ctx.executable, args, PRUNE_TIMEOUT, Point::DockerPrune).await
    else {
        // Global OFF committed before the spawn: no prune ran.
        let reason = gate_reason(Gate::GovernorOff);
        return fail(ctx, id, Failure::Protected(reason.into()), result).await;
    };
    let bytes = output.as_ref().ok().and_then(|output| {
        output
            .stdout_text()
            .lines()
            .find_map(|line| line.strip_prefix("Total reclaimed space:"))
            .and_then(inventory::size_bytes)
    });
    match (output, bytes) {
        (Ok(output), Some(bytes)) if output.success => {
            if bytes > 0 {
                result.deleted += 1;
                result.reclaimed_bytes += bytes;
            }
            let id = id.to_owned();
            ctx.store(move |c| ledger::verified(c, &id, bytes, now()).map(|_| ()))
                .await
        }
        (Ok(output), _) if !output.success => finish(ctx, id, Ok(output), 0, result).await,
        _ => finish(ctx, id, Err(ExecError::Failed), 0, result).await,
    }
}
