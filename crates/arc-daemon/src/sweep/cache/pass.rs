//! One cache pass through the shared GC ledger (SRS 12.10, 12.11).
//!
//! Discovery ([`super::observe`]) runs off the writer at background priority
//! for a cadence pass; every catalogue directory under a scope is recorded
//! (DISCOVERED) with its estimated allocated bytes and its `artifact_records`
//! inventory, then protected through `outcomes::skipped_protected` or made
//! ELIGIBLE, and the kind's observation is published in the same
//! transaction. In [`Mode::Sweep`] with the owned gate allowing deletion,
//! the eligible rows are removed one unit at a time in the [`super::rank`]
//! order. Before each unit a cadence pass yields while a foreground Traffic
//! job is QUEUED and stops once its I/O budget is spent; rows it did not
//! reach stay ELIGIBLE for the next tick.
use super::{
    delete,
    observe::{self, Input, Seen},
    rank, store, trace, KIND,
};
use crate::{
    db_worker::DbClient,
    sweep::{
        db, internal_limits, maintenance,
        owned::{gate, OwnedGate},
        project::{self, inactivity::DAY_MS, priority::Background},
        scan::{Attempt, Mode},
    },
};
use arc_ipc::sweep::{birth::LEVEL_PROVEN, owned as reasons, RunResult, ERROR_UNAVAILABLE};
use arc_storage::{
    artifact_records::{self, Record},
    gc_ledger::{
        self as ledger,
        observation::{self, Member, Scope},
        outcomes, Candidate, Discovery,
    },
    jobs::JobResult,
    learning::rebuild_cost,
    traffic_waiting,
};
use rusqlite::Connection;
use serde_json::json;
use std::{
    sync::atomic::{AtomicI64, Ordering},
    time::Instant,
};

/// The yield reason while a foreground Traffic job waits.
pub(super) const QUEUED: &str = "foreground job queued";
/// The stop reason once the pass's I/O budget is spent.
pub(super) const BUDGET: &str = "budget";

pub(super) fn now() -> u64 {
    crate::db_worker::jobs::now()
}

pub(super) struct Ctx<'a> {
    pub(super) client: &'a DbClient,
    pub(super) deadline: Instant,
    /// A cadence pass: maintenance writer position, background priority,
    /// the I/O budget and foreground yields.
    pub(super) background: bool,
    /// The lowest thread background state the kernel reported at the end of
    /// any of this pass's blocking jobs (`i64::MAX` before the first).
    lowest_priority: AtomicI64,
}

impl<'a> Ctx<'a> {
    pub(super) fn new(client: &'a DbClient, deadline: Instant, background: bool) -> Self {
        Self {
            client,
            deadline,
            background,
            lowest_priority: AtomicI64::new(i64::MAX),
        }
    }

    /// The lowest kernel background state over this pass's blocking jobs:
    /// `1` only when every one ran backgrounded, `0` when any did not, `-1`
    /// when a read failed; `None` before the first job.
    fn priority(&self) -> Option<i64> {
        Some(self.lowest_priority.load(Ordering::Acquire)).filter(|state| *state != i64::MAX)
    }

    pub(super) async fn store<T: Send + 'static>(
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

    /// Filesystem work on the blocking pool; a cadence pass runs it at the
    /// thread's background priority (`project::priority`). The thread's
    /// state, read back from the kernel after the work and before the
    /// priority is restored, joins the pass's [`Self::priority`].
    pub(super) async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, &'static str> {
        let background = self.background;
        let (output, state) = tokio::task::spawn_blocking(move || {
            let _priority = background.then(Background::enter);
            let output = work();
            (output, thread_background())
        })
        .await
        .map_err(|_| ERROR_UNAVAILABLE)?;
        self.lowest_priority
            .fetch_min(i64::from(state), Ordering::AcqRel);
        Ok(output)
    }
}

/// The calling thread's background state as the kernel reports it: `1`
/// backgrounded (low CPU and I/O priority), `0` not, `-1` unreadable.
fn thread_background() -> i32 {
    #[cfg(target_os = "macos")]
    // SAFETY: getpriority on the calling thread only.
    let state = unsafe { libc::getpriority(libc::PRIO_DARWIN_THREAD, 0) };
    #[cfg(not(target_os = "macos"))]
    let state = -1;
    state
}

/// What started a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Trigger {
    /// `sweep.run` or `sweep.scan`.
    Run,
    /// The 24 h cadence.
    Schedule,
    /// Disk Pressure, ahead of the cadence.
    LowDisk,
}

impl Trigger {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Schedule => "schedule",
            Self::LowDisk => "low disk",
        }
    }
}

/// The end of one pass.
pub(super) struct Done {
    pub(super) result: RunResult,
    pub(super) attempt: Attempt,
    /// `QUEUED` or `BUDGET` when it stopped at a unit boundary.
    pub(super) stopped: Option<&'static str>,
}

fn free_bytes() -> Option<u64> {
    use arc_platform::NativeSource;
    match arc_platform::SystemSource::new(Instant::now())
        .sample()
        .filesystem
        .free_bytes
    {
        arc_core::meter::Reading::Available { value } => Some(value),
        _ => None,
    }
}

/// Disk Pressure: `sweeper.disk_pressure` ON and the volume's free bytes
/// below the internal threshold.
pub(super) async fn pressure(ctx: &Ctx<'_>) -> Result<bool, &'static str> {
    if !ctx.store(|c| store::switches(c)).await?.disk_pressure {
        return Ok(false);
    }
    let threshold = internal_limits::current().disk_pressure_free_bytes;
    let free = ctx.blocking(free_bytes).await?;
    Ok(free.is_some_and(|free| free < threshold))
}

async fn foreground_waiting(ctx: &Ctx<'_>) -> Result<bool, &'static str> {
    ctx.store(|c| traffic_waiting::foreground_queued(c)).await
}

/// One eligible cache and its ranking inputs.
pub(super) struct Eligible {
    pub(super) id: String,
    pub(super) masked: String,
    pub(super) shared: bool,
    pub(super) key: rank::Key,
}

#[derive(Default)]
struct Counts {
    candidates: u64,
    protected: u64,
}

fn label(seen: &Seen) -> &'static str {
    match (seen.created_by.is_some(), seen.shared()) {
        (false, _) => "catalogue directory",
        (true, false) => "rebuildable cache · removed permanently",
        (true, true) => "shared dependency cache · removed permanently",
    }
}

fn evidence(seen: &Seen, now_ms: u64, pressure: bool) -> String {
    let mut text = match (seen.newest_ms, &seen.created_by) {
        (Some(at), _) => format!("tree mtime {} days ago", now_ms.saturating_sub(at) / DAY_MS),
        (None, None) => "not created by a tracked build".into(),
        (None, Some(_)) => "tree not read".into(),
    };
    if pressure {
        text.push_str(" · trigger: low disk");
    }
    text
}

fn candidate(seen: &Seen, home: Option<&str>, now_ms: u64, pressure: bool) -> Candidate {
    let owned = seen.created_by.is_some();
    Candidate {
        kind: KIND,
        resource_type: seen.resource_type().into(),
        resource_identity: seen.resource_identity(),
        canonical_path: Some(seen.path.clone()),
        canonical_file_identity: Some(seen.group.encode()),
        ownership_level: if owned { LEVEL_PROVEN } else { "UNKNOWN" }.into(),
        ownership_evidence: if owned {
            "managed birth: created during a tracked build in this folder"
        } else {
            "no tracked build created it"
        }
        .into(),
        gc_reason: if seen.shared() {
            "dormant shared dependency cache"
        } else {
            "inactive rebuildable cache"
        }
        .into(),
        catalogue_class: label(seen).into(),
        masked_path: project::label(&seen.path, home),
        last_activity_at_ms: seen.newest_ms,
        last_activity_evidence: evidence(seen, now_ms, pressure),
        estimated: seen.newest_ms.is_none(),
        estimated_bytes: owned.then_some(seen.bytes),
    }
}

fn inventory(seen: &Seen, resource_id: String, job: &str, at: u64) -> Record {
    let protection = if seen.tree_protected() {
        "PROTECTED"
    } else if seen.shared() {
        "SHARED"
    } else {
        "UNPROTECTED"
    };
    Record {
        resource_id,
        created_by: job.to_owned(),
        size_bytes: seen.bytes,
        reproducible: true,
        protection_state: protection.into(),
        file_identity: seen.file_identity(),
        catalogue_class: seen.class.as_str().into(),
        use_count: seen.use_count,
        rebuild_cost: Some(rank::rebuild_cost(seen.class, &seen.name)),
        newest_mtime_at_ms: seen.newest_ms,
        observed_at_ms: seen.walked_at_ms.unwrap_or(at),
    }
}

/// Record every observation, protect or make eligible, and publish the
/// kind's observation: one transaction.
fn record(
    c: &mut Connection,
    seen: &[Seen],
    home: Option<&str>,
    now_ms: u64,
    pressure: bool,
) -> JobResult<(Vec<Eligible>, OwnedGate, Counts)> {
    let tx = c.transaction()?;
    let gate = gate(&tx, KIND)?;
    let shared_cache = store::switches(&tx)?.shared_cache;
    let at = now();
    let (mut eligible, mut members, mut counts) = (Vec::new(), Vec::new(), Counts::default());
    for seen in seen {
        let candidate = candidate(seen, home, now_ms, pressure);
        let current = ledger::find(&tx, &candidate.resource_type, &candidate.resource_identity)?;
        if current.is_some_and(|row| row.state.in_flight()) {
            continue;
        }
        let row = match ledger::discover(&tx, &candidate, at)? {
            Discovery::Found(row) | Discovery::Refreshed(row) => row,
            _ => continue,
        };
        if let (Some(job), Some(resource)) = (&seen.created_by, store::resource_id(&tx, &row.id)?) {
            artifact_records::upsert(&tx, &inventory(seen, resource, job, at))?;
        }
        let shared_off = seen.shared() && !shared_cache;
        let reason = seen
            .protection
            .or(shared_off.then_some(reasons::PROTECTION_SHARED_CACHE_OFF));
        counts.candidates += 1;
        if let Some(reason) = reason {
            let row = outcomes::skipped_protected(&tx, &row.id, reason, at)?;
            members.extend(Member::frozen(&row));
            counts.protected += 1;
            continue;
        }
        if !ledger::eligible(&tx, &row.id, at)? {
            continue;
        }
        let Some(row) = ledger::get(&tx, &row.id)? else {
            continue;
        };
        members.extend(Member::frozen(&row));
        eligible.push(Eligible {
            id: row.id,
            masked: row.masked_path,
            shared: seen.shared(),
            key: rank::Key {
                rebuild_cost: rank::rebuild_cost(seen.class, &seen.name),
                use_count: seen.use_count,
                created_at_ms: seen.created_at_ms,
                path: seen.path.clone(),
                candidate: Some(rebuild_cost::candidate_key(
                    &seen.group.repository,
                    &seen.name,
                )),
                kind: format!("{}:{}", seen.class.as_str(), seen.name),
                producer: seen.created_by.clone(),
                learned_cost_ms: None,
            },
        });
    }
    rank::learned(&tx, &mut eligible, pressure, |e| &mut e.key)?;
    observation::publish(&tx, Scope::Owned(KIND), &members, at)?;
    tx.commit()?;
    Ok((eligible, gate, counts))
}

fn summary(ctx: &Ctx<'_>, mode: Mode, trigger: Trigger, done: &Done, walks: (u64, u64)) {
    trace::pass(json!({
        "trigger": trigger.as_str(),
        "background": ctx.background,
        "priority": ctx.priority(),
        "mode": if mode == Mode::Scan { "scan" } else { "sweep" },
        "walked": walks.0,
        "reused": walks.1,
        "deleted": done.result.deleted,
        "stopped": done.stopped,
    }));
}

/// One pass. A closed gate skips discovery; [`Mode::Scan`] stops after
/// recording.
pub(super) async fn pass(
    ctx: &Ctx<'_>,
    mode: Mode,
    trigger: Trigger,
) -> Result<Done, &'static str> {
    let mut done = Done {
        result: RunResult::default(),
        attempt: Attempt::Observed { repositories: 0 },
        stopped: None,
    };
    if let OwnedGate::Closed(reason) = ctx.store(|c| gate(c, KIND)).await? {
        done.result.gate = Some(reason.into());
        done.attempt = Attempt::Skipped(reason);
        return Ok(done);
    }
    if mode == Mode::Sweep {
        delete::recover(ctx, &mut done.result).await?;
    }
    let pressure =
        trigger == Trigger::LowDisk || (mode == Mode::Sweep && self::pressure(ctx).await?);
    let limits = internal_limits::current();
    let (scopes, priors) = ctx
        .store(|c| Ok((store::scopes(c)?, store::priors(c)?)))
        .await?;
    if ctx.background && foreground_waiting(ctx).await? {
        trace::yielded(QUEUED, "discovery");
        done.stopped = Some(QUEUED);
        summary(ctx, mode, trigger, &done, (0, 0));
        return Ok(done);
    }
    let home = project::home();
    let (now_ms, wall_ms, deadline) = (crate::sweep::cadence_now_ms(), now(), ctx.deadline);
    let shared_home = home.clone();
    let observed = ctx
        .blocking(move || {
            observe::observe(&Input {
                scopes: &scopes,
                priors: &priors,
                limits,
                now_ms,
                wall_ms,
                home: shared_home.as_deref(),
                deadline,
            })
        })
        .await?;
    let walks = (observed.walked, observed.reused);
    let mut budget = limits.pass_io_budget_entries.saturating_sub(observed.cost);
    let seen = observed.seen;
    let (mut eligible, gate, counts) = ctx
        .store(move |c| record(c, &seen, home.as_deref(), now_ms, pressure))
        .await?;
    if mode == Mode::Scan {
        summary(ctx, mode, trigger, &done, walks);
        return Ok(done);
    }
    done.result.candidates += counts.candidates;
    done.result.protected += counts.protected;
    if let OwnedGate::RecordOnly(reason) = gate {
        done.result.scan_only = true;
        done.result.gate = Some(reason.into());
    }
    rank::order(&mut eligible, pressure, |e| &e.key);
    let order: Vec<&str> = eligible.iter().map(|e| e.masked.as_str()).collect();
    trace::order(trigger.as_str(), pressure, &order);
    for target in eligible.iter().filter(|_| gate.allows_deletion()) {
        if ctx.background && foreground_waiting(ctx).await? {
            trace::yielded(QUEUED, &target.masked);
            done.stopped = Some(QUEUED);
            break;
        }
        if ctx.background && budget == 0 {
            trace::yielded(BUDGET, &target.masked);
            done.stopped = Some(BUDGET);
            break;
        }
        let spent = delete::delete(ctx, &target.id, target.shared, &mut done.result).await?;
        budget = budget.saturating_sub(spent);
    }
    summary(ctx, mode, trigger, &done, walks);
    Ok(done)
}
