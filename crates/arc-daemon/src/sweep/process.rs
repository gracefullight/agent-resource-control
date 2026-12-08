//! Lane C: the orphan Process Reaper as the `process` sweep kind (SRS 12.6;
//! `sweeper.processes`, default ON). Lane-owned entry module, wired by the
//! owned-resources contract into `sweep.scan`, `sweep.inventory`,
//! `sweep.history` (ledger kind `process`), `sweep.run` and the cadence.
//!
//! Two candidate sources share one gate ([`super::owned::gate`]), one pass
//! lock, one ledger kind and one observed scope (`process`):
//! - Registered managed-exec children (`crate::reaper`): the bounded Reaper
//!   is the production pass of this kind. It keeps its wrapper-mediated
//!   signalling, its fenced decisions (the only source of
//!   `gc.process.terminated`) and its validators; each decision is mirrored
//!   onto a ledger row claimed on the Reaper's own `MANAGED_PROCESS`
//!   resource row ([`exec`]). `ARC_REAPER=process` stays the fixture policy:
//!   with it, the Reaper's own fixture loop owns these children.
//! - Descendants of an `arcctl launch` session that outlived the closed
//!   session, recorded PROVEN by the launch route's birth recognizer
//!   (`launch_process`; [`descendants`], [`terminate`]).
//!
//! A pass runs through `arcctl sweep run --now`, `sweep scan` (record only)
//! and the sweep cadence. The cadence is inert with zero candidates: without
//! a registered child whose wrapper or owner session ended, and without a
//! process in a leaderless process group, it makes no writer admission and
//! no wrapper round trip ([`inert`]). The first tick (or the first run)
//! runs the kind's restart verifier ([`recover`]).
use super::{db, maintenance, owned::OwnedGate, scan};
use crate::db_worker::DbClient;
use arc_ipc::sweep::{inventory::ScanResult, RunResult, SweepKind};
use arc_storage::{
    gc_ledger::observation::{self, Member, Scope},
    jobs::{JobError, JobResult},
};
use rusqlite::Connection;
use std::{
    future::Future,
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

mod descendants;
pub(crate) mod exec;
mod native;
mod recover;
mod store;
mod terminate;

const KIND: SweepKind = SweepKind::Process;
/// SRS 12.2: an ended session's orphan becomes eligible after ten minutes.
pub(crate) const SESSION_GRACE_MS: u64 = 600_000;
/// Time allowed for SIGTERM before the escalation is considered.
pub(crate) const TERM_GRACE_MS: u64 = 5_000;
const PASS_BUDGET: Duration = Duration::from_secs(60);

/// One pass at a time: scheduled, `run --now` or `scan`.
static PASS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// The restart verifier ran on this daemon.
static RECOVERED: AtomicBool = AtomicBool::new(false);

/// One managed-exec pass of this kind over a context and a tally.
pub(crate) type ExecPass =
    for<'a> fn(&'a Ctx<'a>, &'a Mutex<Tally>) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

/// The managed-exec Reaper's hooks, installed by `crate::reaper::start`
/// unless the `ARC_REAPER=process` fixture policy owns those children.
pub(crate) struct ExecHooks {
    /// In-memory and native evidence only: may a pass have work?
    pub pending: fn() -> bool,
    pub run: ExecPass,
}

static EXEC: OnceLock<ExecHooks> = OnceLock::new();

/// Called once by `crate::reaper::start` in sweep mode.
pub(crate) fn install_exec(hooks: ExecHooks) {
    let _ = EXEC.set(hooks);
}

/// How a pass treats what it finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// `sweep scan`: record candidates and protections only.
    Scan,
    /// `sweep run` and the cadence: claim and terminate under the gate.
    Sweep,
}

/// What one pass found and did, shared by both candidate sources.
#[derive(Debug, Default)]
pub(crate) struct Tally {
    pub candidates: u64,
    pub protected: u64,
    pub terminated: u64,
    pub failed: u64,
    pub reclaimed_bytes: u64,
    pub scan_only: bool,
    /// Frozen right after protect or eligible (observation contract).
    pub members: Vec<Member>,
}

impl Tally {
    pub(crate) fn add(tally: &Mutex<Tally>, update: impl FnOnce(&mut Tally)) {
        update(&mut tally.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

/// One pass's context.
pub(crate) struct Ctx<'a> {
    pub client: &'a DbClient,
    pub deadline: Instant,
    pub background: bool,
    pub mode: Mode,
    pub gate: OwnedGate,
    pub now: u64,
}

impl Ctx<'_> {
    pub(crate) async fn store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> JobResult<T> + Send + 'static,
    ) -> Result<T, &'static str> {
        let result = if self.background {
            maintenance(self.client, self.deadline, work).await?
        } else {
            db(self.client, self.deadline, work).await?
        };
        result.map_err(JobError::code)
    }
}

async fn read_gate(
    client: &DbClient,
    deadline: Instant,
    background: bool,
) -> Result<OwnedGate, &'static str> {
    let read = |c: &mut Connection| super::owned::gate(c, KIND);
    let gate = if background {
        maintenance(client, deadline, read).await?
    } else {
        db(client, deadline, read).await?
    };
    gate.map_err(JobError::code)
}

/// One pass of both sources. `None` when a master switch is closed.
async fn pass(
    client: &DbClient,
    deadline: Instant,
    mode: Mode,
    background: bool,
) -> Result<(OwnedGate, Option<Tally>), &'static str> {
    let gate = read_gate(client, deadline, background).await?;
    if !gate.allows_scan() {
        return Ok((gate, None));
    }
    let ctx = Ctx {
        client,
        deadline,
        background,
        mode,
        gate,
        now: super::cadence_now_ms(),
    };
    if mode == Mode::Sweep && !RECOVERED.load(Ordering::Acquire) {
        recover::recover(&ctx).await?;
        RECOVERED.store(true, Ordering::Release);
    }
    let tally = Mutex::new(Tally::default());
    if let Some(exec) = EXEC.get() {
        (exec.run)(&ctx, &tally).await;
    }
    descendants::pass(&ctx, &tally).await?;
    let tally = tally.into_inner().unwrap_or_else(|e| e.into_inner());
    let members = tally.members.clone();
    let now = ctx.now;
    let published = !members.is_empty();
    ctx.store(move |c| publish(c, &members, published, now))
        .await?;
    Ok((gate, Some(tally)))
}

/// Publish the pass's observation when it found something or replaces an
/// earlier one; an empty pass over an empty scope writes nothing.
fn publish(c: &mut Connection, members: &[Member], found: bool, now: u64) -> JobResult<()> {
    let scope = Scope::Owned(KIND);
    if found || observation::stored(c, KIND, scope.id())?.is_some() {
        observation::publish(c, scope, members, now)?;
    }
    Ok(())
}

/// `sweep.scan` of this kind: discovery and recording only.
pub(crate) async fn scan(client: &DbClient, deadline: Instant) -> Result<ScanResult, &'static str> {
    let _pass = PASS.lock().await;
    let (gate, tally) = pass(client, deadline, Mode::Scan, false).await?;
    let attempt = match (&tally, gate) {
        (Some(_), _) => scan::Attempt::Observed { repositories: 0 },
        (None, gate) => scan::Attempt::Skipped(gate.reason().unwrap_or("sweeper off")),
    };
    let found = tally.as_ref().is_some_and(|t| t.candidates > 0);
    if !found
        && !db(client, deadline, |c| store::has_scope(c))
            .await?
            .map_err(JobError::code)?
    {
        return Ok(super::owned::no_scope_scan());
    }
    let id = arc_ipc::sweep::owned::scope_id(KIND).unwrap_or_default();
    let scoped = vec![scan::Scoped {
        scope_id: id.into(),
        label: id.into(),
        attempt,
    }];
    scan::finish(client, KIND, scoped, deadline).await
}

/// `arcctl sweep run --now --kind process`.
pub(crate) async fn run_now(
    client: &DbClient,
    deadline: Instant,
) -> Result<RunResult, &'static str> {
    let _pass = PASS.lock().await;
    super::summary::around(client, KIND, false, async {
        let (gate, tally) = pass(client, deadline, Mode::Sweep, false).await?;
        Ok(result(gate, tally))
    })
    .await
}

fn result(gate: OwnedGate, tally: Option<Tally>) -> RunResult {
    let tally = tally.unwrap_or_default();
    RunResult {
        repositories: 0,
        candidates: tally.candidates,
        protected: tally.protected,
        deleted: tally.terminated,
        failed: tally.failed,
        reclaimed_bytes: tally.reclaimed_bytes,
        scan_only: tally.scan_only || matches!(gate, OwnedGate::RecordOnly(_)),
        gate: gate.reason().map(Into::into),
    }
}

/// Whether a scheduled pass can have anything to do, from in-memory and
/// native evidence only: no writer admission and no wrapper round trip.
pub(crate) fn inert(exec_pending: bool, orphaned_group: impl FnOnce() -> bool) -> bool {
    !exec_pending && !orphaned_group()
}

/// One tick of the sweep cadence; `first` runs the restart verifier.
pub(crate) async fn cadence(client: &DbClient, first: bool) {
    let client = client.clone();
    drop(tokio::spawn(async move {
        let Ok(_pass) = PASS.try_lock() else {
            return;
        };
        let deadline = Instant::now() + PASS_BUDGET;
        if first && !RECOVERED.load(Ordering::Acquire) {
            let ctx = Ctx {
                client: &client,
                deadline,
                background: true,
                mode: Mode::Sweep,
                gate: OwnedGate::Closed("restart"),
                now: super::cadence_now_ms(),
            };
            if recover::recover(&ctx).await.is_ok() {
                RECOVERED.store(true, Ordering::Release);
            }
        }
        let exec_pending = EXEC.get().is_some_and(|exec| (exec.pending)());
        if inert(exec_pending, native::orphaned_group_exists) {
            return;
        }
        let _ = super::summary::around(&client, KIND, true, async {
            let (gate, tally) = pass(&client, deadline, Mode::Sweep, true).await?;
            Ok(result(gate, tally))
        })
        .await;
    }));
}

/// Whether the kind's one scope exists (shown by `sweep.inventory`).
pub(crate) fn has_scope(connection: &Connection) -> JobResult<bool> {
    store::has_scope(connection)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zero candidates: neither source asks for the database or a wrapper,
    /// and the native group check is not even read when a child is pending.
    #[test]
    fn a_pass_without_candidates_is_inert() {
        assert!(inert(false, || false));
        assert!(!inert(false, || true));
        assert!(!inert(true, || unreachable!("a pending child decides")));
        let empty = result(OwnedGate::Allowed, None);
        assert_eq!(empty, RunResult::default());
        let off = result(OwnedGate::RecordOnly("sweeper.processes off"), None);
        assert!(off.scan_only && off.gate.as_deref() == Some("sweeper.processes off"));
    }
}
