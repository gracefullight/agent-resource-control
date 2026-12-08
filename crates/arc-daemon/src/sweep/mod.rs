//! Phase 3 sweeps and anonymous usage statistics: the shared daemon wiring
//! (contract, wave 1). Lanes own [`project`] (A), [`docker`] (B) and
//! [`telemetry`] (C) from wave 2.
//!
//! - IPC: `connection::sweep_dispatch` decodes `sweep.*` and
//!   `telemetry.status` into [`Input`]; [`handle`] answers them through the
//!   existing owner-authenticated policy handler.
//! - Storage: lanes run bounded closures on the single writer with
//!   [`db`]; filesystem walks and Docker calls stay off the writer.
//! - Cadence: [`cadence`] runs on the existing retention schedule
//!   (`db_worker::retention`), so no new timer exists. Each lane decides
//!   whether its 24 h pass or check is due; the first tick also runs each
//!   lane's restart reconciliation of DELETING ledger rows.
//! - Health: the `sweeper` field of `hello`/`health`/`doctor` is derived
//!   from the switches and the active targets ([`SweeperHealth::derive`]),
//!   refreshed after every switch commit and by the lanes.
//!
//! **Test seam.** With `ARC_SWEEP_CLOCK_SHIFT_FILE` set to an absolute path,
//! [`cadence_now_ms`] adds the signed whole ms that file holds (read on every
//! call; none, unreadable or invalid: 0). Only the sweep cadence's due
//! decisions and recorded check times use it; no other clock moves. Without
//! the variable nothing is read and it equals `jobs::now()`. The retention
//! schedule's own test seams (`ARC_RETENTION_INTERVAL_MS`,
//! `ARC_SWEEP_TICK_FILE`) are documented in `retention`; the project pass's
//! background-priority readback (`ARC_SWEEP_PRIORITY_FILE`) in
//! `project::priority`.
//!
//! Headless Sweeper (contract): [`scan`] answers `sweep.scan` and
//! `sweep.inventory` (headless lane), [`metrics`] answers `sweep.metrics`
//! (metrics lane) and [`start_guard`] orders every new destructive start
//! after the committed Governor master switch (global-OFF lane).
//!
//! Owned resources (contract): the kinds `worktree` ([`worktree`], Lane A),
//! `browser` ([`browser`], Lane B) and `process` ([`process`], Lane C) are
//! dispatched to their lane entry modules for scan, inventory, run and the
//! cadence, gated by [`owned::gate`]; [`births`] answers `sweep.birth`.
//!
//! Conversation-cache contract: `conversation` ([`conversation`], Lane A)
//! and `cache` ([`cache`], Lane B) are dispatched the same way; the shared
//! safety validator is [`safety`] (Lane C) and the internal thresholds are
//! [`internal_limits`] (`ARC_SWEEP_LIMITS_FILE`).
//!
//! Switch catalogue (Lane C): every kind's destructive pass records its
//! cleanup summary through [`summary`] (`notifications.cleanup`).
//!
//! Phase-3-closeout contract: merged owners and their lease reconciliation
//! are [`leases`] (Lane A); ARC-created containers stay in [`docker`]
//! (Lane B).
pub(crate) mod births;
pub(crate) mod browser;
pub(crate) mod cache;
pub(crate) mod conversation;
pub(crate) mod docker;
pub(crate) mod internal_limits;
pub(crate) mod leases;
pub(crate) mod metrics;
pub(crate) mod owned;
pub(crate) mod process;
pub(crate) mod project;
pub(crate) mod safety;
pub(crate) mod scan;
pub(crate) mod start_guard;
pub(crate) mod summary;
pub(crate) mod telemetry;
pub(crate) mod worktree;

#[cfg(test)]
pub(crate) use crate::connection::sweep_dispatch::switch_inputs;
pub(crate) use crate::connection::sweep_dispatch::{
    health, refresh_health, set_docker_available, Input,
};
use crate::db_worker::DbClient;
use arc_ipc::sweep::{self as wire, RunRequest, SweepKind};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

/// Run one bounded closure on the single SQLite writer for a client request.
pub(crate) async fn db<T: Send + 'static>(
    client: &DbClient,
    deadline: Instant,
    work: impl FnOnce(&mut rusqlite::Connection) -> T + Send + 'static,
) -> Result<T, &'static str> {
    crate::db_worker::jobs::sweep(client, deadline, false, work).await
}

/// [`db`] for the daemon's own background work (cadence passes, startup):
/// it takes the writer's reserved maintenance position, never a client
/// queue slot or outstanding count. `DB_BUSY` means retry on a later tick.
pub(crate) async fn maintenance<T: Send + 'static>(
    client: &DbClient,
    deadline: Instant,
    work: impl FnOnce(&mut rusqlite::Connection) -> T + Send + 'static,
) -> Result<T, &'static str> {
    crate::db_worker::jobs::sweep(client, deadline, true, work).await
}

fn json<T: serde::Serialize>(value: T) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(value).map_err(|_| wire::ERROR_UNAVAILABLE)
}

/// Answer one decoded request. Mutations were already refused for
/// narrowed (adapter) roles by the dispatcher.
pub(crate) async fn handle(
    client: DbClient,
    input: Input,
    peer: u32,
    deadline: Instant,
) -> Result<serde_json::Value, &'static str> {
    match input {
        Input::Capabilities => json(wire::SweepCapabilities::supported()),
        Input::Roots(request) => json(project::roots(&client, request, deadline).await?),
        Input::Run(RunRequest {
            kind: SweepKind::Project,
        }) => json(project::run_now(&client, deadline).await?),
        Input::Run(RunRequest {
            kind: SweepKind::Docker,
        }) => json(docker::run_now(&client, deadline).await?),
        Input::Run(RunRequest {
            kind: SweepKind::Worktree,
        }) => json(worktree::run_now(&client, deadline).await?),
        Input::Run(RunRequest {
            kind: SweepKind::Browser,
        }) => json(browser::run_now(&client, deadline).await?),
        Input::Run(RunRequest {
            kind: SweepKind::Process,
        }) => json(process::run_now(&client, deadline).await?),
        Input::Run(RunRequest {
            kind: SweepKind::Conversation,
        }) => json(conversation::run_now(&client, deadline).await?),
        Input::Run(RunRequest {
            kind: SweepKind::Cache,
        }) => json(cache::run_now(&client, deadline).await?),
        Input::Birth(report) => json(births::ingest(&client, *report, peer, deadline).await?),
        Input::History(request) => {
            let entries = db(&client, deadline, move |connection| {
                arc_storage::gc_ledger::activity(connection, request.kind, request.limit())
            })
            .await?
            .map_err(|error| error.code())?;
            json(wire::HistoryResult { entries })
        }
        Input::DockerStatus => json(docker::status(&client, deadline).await?),
        Input::TelemetryStatus => json(telemetry::status(&client, deadline).await?),
        Input::Scan(request) => {
            let result = scan::scan(&client, request, deadline).await?;
            if !wire::inventory::valid_scan_result(&result, &request) {
                return Err(wire::ERROR_UNAVAILABLE);
            }
            json(result)
        }
        Input::Inventory(request) => {
            let result = scan::inventory(&client, request.clone(), deadline).await?;
            if !wire::inventory::valid_inventory_result(&result, &request) {
                return Err(wire::ERROR_UNAVAILABLE);
            }
            json(result)
        }
        Input::Metrics => json(metrics::read(&client, deadline).await?),
    }
}

const CLOCK_SHIFT_ENV: &str = "ARC_SWEEP_CLOCK_SHIFT_FILE";

/// The wall clock of the sweep cadence in ms since the epoch: `jobs::now()`
/// plus the test seam's shift (see the module docs).
pub(crate) fn cadence_now_ms() -> u64 {
    let now = crate::db_worker::jobs::now();
    let Some(path) = std::env::var_os(CLOCK_SHIFT_ENV)
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
    else {
        return now;
    };
    let shift = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| text.trim().parse::<i64>().ok())
        .unwrap_or(0);
    now.saturating_add_signed(shift)
}

static FIRST_TICK: AtomicBool = AtomicBool::new(true);

/// One tick of the existing retention schedule. Never blocks it for long:
/// each lane spawns its own low-priority work.
pub(crate) async fn cadence(client: &DbClient) {
    let first = FIRST_TICK.swap(false, Ordering::AcqRel);
    project::cadence(client, first).await;
    docker::cadence(client, first).await;
    telemetry::cadence(client, first).await;
    worktree::cadence(client, first).await;
    browser::cadence(client, first).await;
    process::cadence(client, first).await;
    conversation::cadence(client, first).await;
    cache::cadence(client, first).await;
}

/// Load the health inputs once before the ready line is printed.
pub(crate) async fn startup_health(
    client: &DbClient,
    limits: &crate::limits::RuntimeLimits,
) -> &'static str {
    let deadline = Instant::now() + limits.db_response_timeout;
    let _ = maintenance(client, deadline, |connection| refresh_health(connection)).await;
    health().sentence()
}

#[cfg(test)]
mod tests;
