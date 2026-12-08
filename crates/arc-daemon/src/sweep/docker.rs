//! Lane B: Local Docker Sweep (SRS 12.15, SWP-032..035).
//!
//! The daemon uses only the docker executable named by `ARC_DOCKER_PATH`
//! and never searches PATH; without it `sweeper.docker` is unavailable with
//! a readable reason and no process is started.
//!
//! - Compatibility ([`check`], SWP-032): the current context's endpoint is
//!   classified by scheme only (`unix`/`npipe` local, `ssh`/`tcp` remote) and
//!   a remote engine is never contacted; then `docker version` and
//!   `docker system df` must succeed against a compatible engine. It runs on
//!   the first retention tick after start, every 24 h, before every pass,
//!   and on a status read when no result is recorded.
//! - A pass ([`pass`]) reads the inventory, decides candidates and
//!   exclusions ([`plan`]), and deletes each resource with its own `rm`,
//!   `rmi` or `volume rm` call through the GC ledger, plus the BuildKit cache
//!   with `docker builder prune --filter until=`; never `system prune`.
//! - Restart: every pass first reconciles the Docker ledger rows left
//!   DELETING; a resource whose identity changed is never deleted.
use super::db;
use crate::db_worker::DbClient;
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::{
        docker::{self as wire, DockerStatus, UnavailableReason},
        RunResult, SweepKind,
    },
};
use std::{
    future::Future,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

mod exec;
mod inventory;
mod job_events;
mod pass;
mod plan;
mod store;

/// The only configuration source for the docker executable.
pub(crate) const DOCKER_PATH_ENV: &str = "ARC_DOCKER_PATH";
const PASS_BUDGET: Duration = Duration::from_secs(1800);

/// Docker processes started since daemon start.
static SPAWNS: AtomicU64 = AtomicU64::new(0);
/// The next due background check and pass, in ms since the epoch.
static NEXT_PASS_AT_MS: AtomicU64 = AtomicU64::new(0);
/// The last compatibility verdict and when it was taken.
static LAST_CHECK: Mutex<Option<(Result<(), UnavailableReason>, u64)>> = Mutex::new(None);
/// One Docker pass at a time (scheduled or `run --now`).
static PASS_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(test)]
pub(crate) fn spawns_started() -> u64 {
    SPAWNS.load(Ordering::Acquire)
}
fn count_spawn() {
    SPAWNS.fetch_add(1, Ordering::AcqRel);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Config {
    pub(crate) executable: Option<PathBuf>,
}
/// Contract constructors (wave 1): lanes may change the fields, never these
/// signatures, so the contract tests build configurations only through them.
impl Config {
    /// No configured executable.
    #[cfg(test)]
    pub(crate) fn none() -> Self {
        Self::from_parts(None)
    }
    pub(crate) fn from_parts(executable: Option<PathBuf>) -> Self {
        Self { executable }
    }
    pub(crate) fn from_env() -> Self {
        Self::from_parts(
            std::env::var_os(DOCKER_PATH_ENV)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
        )
    }
}

/// The compatibility verdict for `config`. Without a configured executable
/// nothing is started and no PATH lookup happens.
pub(crate) async fn check(config: &Config) -> Result<(), UnavailableReason> {
    let Some(executable) = &config.executable else {
        return Err(UnavailableReason::NotConfigured);
    };
    inventory::compatibility(executable).await
}

fn last_check() -> Option<(Result<(), UnavailableReason>, u64)> {
    *LAST_CHECK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// [`check`] and record its verdict for the status read and the health.
async fn check_and_record(config: &Config) -> Result<(), UnavailableReason> {
    let verdict = check(config).await;
    *LAST_CHECK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner()) =
        Some((verdict, crate::sweep::cadence_now_ms()));
    super::set_docker_available(verdict.is_ok());
    verdict
}

/// `sweep.docker_status`: the recorded verdict with its last and next check.
pub(crate) async fn status(
    client: &DbClient,
    deadline: Instant,
) -> Result<DockerStatus, &'static str> {
    let (switch, named) = db(client, deadline, |connection| {
        use arc_storage::sweep_switch::enabled;
        Ok::<_, arc_storage::jobs::JobError>((
            enabled(connection, Key::SweeperDocker)?,
            enabled(connection, Key::SweeperDockerNamedVolumes)?,
        ))
    })
    .await?
    .map_err(|error| error.code())?;
    let (verdict, checked) = match last_check() {
        Some(record) => record,
        None => {
            let _pass = PASS_LOCK.lock().await;
            match last_check() {
                Some(record) => record,
                None => {
                    check_and_record(&Config::from_env()).await.ok();
                    last_check().unwrap_or((Err(UnavailableReason::NotChecked), 0))
                }
            }
        }
    };
    let mut status = match verdict {
        Ok(()) => DockerStatus {
            available: true,
            reason: None,
            message: None,
            switch_enabled: switch,
            named_volumes_enabled: named,
            last_checked_at_ms: None,
            next_check_at_ms: None,
        },
        Err(reason) => DockerStatus::unavailable(reason, switch, named),
    };
    if checked > 0 {
        status.last_checked_at_ms = Some(checked);
        status.next_check_at_ms = Some(checked.saturating_add(wire::CHECK_PERIOD_MS));
    }
    Ok(status)
}

/// One checked pass under the pass lock; nothing runs while unavailable.
async fn checked_pass(
    client: &DbClient,
    deadline: Instant,
    background: bool,
) -> Result<RunResult, &'static str> {
    let _pass = PASS_LOCK.lock().await;
    let config = Config::from_env();
    match (check_and_record(&config).await, &config.executable) {
        (Ok(()), Some(executable)) => {
            let mode = super::scan::Mode::Sweep;
            let outcome = super::summary::around(client, SweepKind::Docker, background, async {
                pass::pass(client, executable, deadline, background, mode)
                    .await
                    .map(|(result, _)| result)
            })
            .await;
            super::telemetry::record_outcome(client, SweepKind::Docker, background, outcome).await
        }
        (verdict, _) => {
            let reason = verdict.err();
            super::telemetry::record_unavailable(client, SweepKind::Docker, background, reason)
                .await;
            Ok(RunResult {
                gate: Some(wire::GATE_UNAVAILABLE.into()),
                ..RunResult::default()
            })
        }
    }
}

/// `sweep.scan` of the Docker scope under the pass lock: the scan gates,
/// the compatibility check, then discovery and recording only (no recovery, claim, delete or
/// prune). No telemetry pass outcome is recorded.
pub(crate) async fn scan(
    client: &DbClient,
    deadline: Instant,
) -> Result<arc_ipc::sweep::inventory::ScanResult, &'static str> {
    use super::scan::{Attempt, Mode, Scoped};
    let _pass = PASS_LOCK.lock().await;
    // A closed switch skips the scope before any Docker command, including
    // the compatibility check (the legacy run path is unchanged).
    let attempt = match pass::closed(client, deadline, false).await? {
        Some(reason) => Attempt::Skipped(reason),
        None => {
            let config = Config::from_env();
            match (check_and_record(&config).await, &config.executable) {
                (Ok(()), Some(executable)) => {
                    pass::pass(client, executable, deadline, false, Mode::Scan)
                        .await?
                        .1
                }
                (verdict, _) => Attempt::Unavailable(
                    verdict
                        .err()
                        .unwrap_or(UnavailableReason::NotConfigured)
                        .message(),
                ),
            }
        }
    };
    let scope = arc_ipc::sweep::inventory::DOCKER_SCOPE;
    let scoped = vec![Scoped {
        scope_id: scope.into(),
        label: scope.into(),
        attempt,
    }];
    super::scan::finish(client, SweepKind::Docker, scoped, deadline).await
}

/// `arcctl sweep run --now --kind docker`.
pub(crate) async fn run_now(
    client: &DbClient,
    deadline: Instant,
) -> Result<RunResult, &'static str> {
    checked_pass(client, deadline, false).await
}

/// One retention tick: at the first tick after start and every 24 h the
/// compatibility check runs and, when it passes, one pass at low priority
/// on its own task. A pass the writer could not take is retried next tick.
pub(crate) async fn cadence(client: &DbClient, first: bool) {
    let client = client.clone();
    let now_ms = crate::sweep::cadence_now_ms();
    drop(schedule_pass(&NEXT_PASS_AT_MS, first, now_ms, async move {
        checked_pass(&client, Instant::now() + PASS_BUDGET, true).await
    }));
}

fn next_pass_after_tick(first: bool, next_at_ms: u64, now_ms: u64) -> Option<u64> {
    (first || now_ms >= next_at_ms).then(|| now_ms.saturating_add(wire::CHECK_PERIOD_MS))
}

fn schedule_pass(
    next_pass_at_ms: &'static AtomicU64,
    first: bool,
    now_ms: u64,
    pass: impl Future<Output = Result<RunResult, &'static str>> + Send + 'static,
) -> Option<tokio::task::JoinHandle<()>> {
    let next = next_pass_after_tick(first, next_pass_at_ms.load(Ordering::Acquire), now_ms)?;
    next_pass_at_ms.store(next, Ordering::Release);
    Some(tokio::spawn(async move {
        if pass.await.is_err() {
            next_pass_at_ms.store(0, Ordering::Release);
        }
    }))
}

#[cfg(test)]
mod cadence_tests {
    use super::*;

    #[tokio::test]
    async fn docker_cadence_runs_at_start_and_after_24_hours_and_retries_a_failed_pass() {
        const START: u64 = 1_800_000_000_000;
        const DUE: u64 = START + 86_400_000;
        static NEXT: AtomicU64 = AtomicU64::new(DUE);

        schedule_pass(&NEXT, true, START, async { Ok(RunResult::default()) })
            .expect("first tick must start a pass")
            .await
            .unwrap();
        assert!(schedule_pass(&NEXT, false, DUE - 1, async {
            panic!("pass started before 24 hours")
        })
        .is_none());
        schedule_pass(&NEXT, false, DUE, async { Err("DB_BUSY") })
            .expect("pass must start at 24 hours")
            .await
            .unwrap();
        schedule_pass(&NEXT, false, DUE + 1, async { Ok(RunResult::default()) })
            .expect("failed pass must retry on the next tick")
            .await
            .unwrap();
        assert_eq!(NEXT.load(Ordering::Acquire), DUE + 1 + 86_400_000);
    }
}
