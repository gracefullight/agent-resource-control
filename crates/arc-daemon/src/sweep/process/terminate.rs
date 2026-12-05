//! Termination of claimed launch descendants (SRS 12.6 kill rules 4-8).
//!
//! CLAIMED -> REVALIDATED (all four identity fields and the group read
//! again) -> DELETING (the gate read again) -> SIGTERM under a start permit
//! at `Point::ReaperTerm`, after one more identity check immediately before
//! `kill`. An end observed within [`TERM_WAIT`] is VERIFIED at once; else
//! the row stays DELETING. A later pass, once [`super::TERM_GRACE_MS`] has
//! passed on the sweep clock, reads the gate again, re-verifies all four
//! fields and sends SIGKILL only to a survivor (`Point::ReaperKill`), then
//! confirms that no member of the owned group is left. A process whose
//! identity changed is never signalled: its row fails `identity changed`.
//! Each signal is recorded.
//!
//! The confirmed owned scope is the recorded process group when every live
//! member of that group is a verified owned process of this pass; otherwise
//! each verified process is signalled on its own.
use super::{
    native::{self, Identity, Recorded, Target},
    store::{self, SignalRecord},
    Ctx, Tally, TERM_GRACE_MS,
};
use crate::sweep::{
    owned::{self, OwnedGate},
    start_guard::{self, Point},
};
use arc_ipc::sweep::{owned::PROTECTION_IDENTITY_CHANGED, GcState, SweepKind};
use arc_storage::{
    gc_ledger::{self as ledger, outcomes, Claim, Failure},
    sweep_switch::Gate,
};
use std::{collections::BTreeMap, sync::Mutex, time::Duration};

/// How long a pass observes a graceful end after SIGTERM.
const TERM_WAIT: Duration = Duration::from_millis(500);
/// How long a pass observes the end after SIGKILL before it is unconfirmed.
const KILL_WAIT: Duration = Duration::from_secs(2);

/// One claimed (or resumed) row with its birth record.
#[derive(Debug, Clone)]
pub(super) struct Claimed {
    pub row_id: String,
    pub resource_id: String,
    pub record: Recorded,
    pub group: Option<u32>,
    pub bytes: u64,
    pub state: GcState,
    /// When a DELETING row entered DELETING (its SIGTERM), sweep clock.
    pub since_ms: u64,
}

/// The confirmed owned scope of each set of rows.
fn units(rows: Vec<Claimed>) -> Vec<(Target, Vec<Claimed>)> {
    let mut groups: BTreeMap<Option<u32>, Vec<Claimed>> = BTreeMap::new();
    for row in rows {
        groups.entry(row.group).or_default().push(row);
    }
    let mut units = Vec::new();
    for (group, rows) in groups {
        let live = group.map(native::group_members).unwrap_or_default();
        let owned = !live.is_empty()
            && live
                .iter()
                .all(|p| rows.iter().any(|row| row.record.process == *p));
        match group {
            Some(group) if owned => units.push((Target::Group(group), rows)),
            _ => units.extend(
                rows.into_iter()
                    .map(|row| (Target::Process(row.record.process.pid), vec![row])),
            ),
        }
    }
    units
}

fn group(target: &Target) -> Option<u32> {
    match target {
        Target::Group(group) => Some(*group),
        Target::Process(_) => None,
    }
}

async fn fail(ctx: &Ctx<'_>, rows: &[Claimed], failure: Failure, tally: &Mutex<Tally>) {
    let (ids, now) = (ids(rows), ctx.now);
    let failed = ctx
        .store(move |c| {
            for id in &ids {
                ledger::fail(c, id, &failure, now)?;
            }
            Ok(ids.len() as u64)
        })
        .await;
    Tally::add(tally, |t| t.failed += failed.unwrap_or(0));
}

fn ids(rows: &[Claimed]) -> Vec<String> {
    rows.iter().map(|row| row.row_id.clone()).collect()
}

async fn verified(
    ctx: &Ctx<'_>,
    rows: &[Claimed],
    tally: &Mutex<Tally>,
) -> Result<(), &'static str> {
    let done: Vec<(String, String, u64)> = rows
        .iter()
        .map(|r| (r.row_id.clone(), r.resource_id.clone(), r.bytes))
        .collect();
    let now = ctx.now;
    let bytes: u64 = ctx
        .store(move |c| {
            let tx = c.transaction()?;
            let mut bytes = 0u64;
            for (id, resource, reclaimed) in &done {
                ledger::verified(&tx, id, *reclaimed, now)?;
                store::settle(&tx, resource, "RECLAIMED")?;
                bytes = bytes.saturating_add(*reclaimed);
            }
            tx.commit()?;
            Ok(bytes)
        })
        .await?;
    Tally::add(tally, |t| {
        t.terminated += rows.len() as u64;
        t.reclaimed_bytes = t.reclaimed_bytes.saturating_add(bytes);
    });
    Ok(())
}

/// Why a signal was not sent.
enum Unsent {
    Identity,
    GloballyOff,
    Barrier,
}

/// Send one signal to a unit under a start permit, after its identity was
/// verified again immediately before `kill`; record it on success.
async fn send(
    ctx: &Ctx<'_>,
    target: &Target,
    rows: &[Claimed],
    signal: (&'static str, i32),
    point: Point,
) -> Result<(), Unsent> {
    if !start_guard::loaded() {
        let _ = ctx
            .store(|c| {
                start_guard::load(c);
                Ok(())
            })
            .await;
    }
    start_guard::wait(point)
        .await
        .map_err(|_| Unsent::Barrier)?;
    let records: Vec<Recorded> = rows.iter().map(|r| r.record.clone()).collect();
    let group = rows.first().and_then(|r| r.group);
    {
        let _permit = start_guard::begin().ok_or(Unsent::GloballyOff)?;
        if !native::signal(target, &records, group, signal.1) {
            return Err(Unsent::Identity);
        }
    }
    let at_ms = ctx.now;
    let scope = match target {
        Target::Group(_) => "group",
        Target::Process(_) => "process",
    };
    let sent: Vec<(String, u32)> = rows
        .iter()
        .map(|r| (r.row_id.clone(), r.record.process.pid))
        .collect();
    let _ = ctx
        .store(move |c| {
            for (ledger_id, pid) in &sent {
                let record = SignalRecord {
                    ledger_id,
                    signal: signal.0,
                    pid: *pid,
                    group,
                    scope,
                    at_ms,
                };
                store::record_signal(c, &record)?;
            }
            Ok(())
        })
        .await;
    Ok(())
}

async fn unsent(ctx: &Ctx<'_>, rows: &[Claimed], why: Unsent, tally: &Mutex<Tally>) {
    let failure = match why {
        Unsent::Identity => Failure::Protected(PROTECTION_IDENTITY_CHANGED.into()),
        Unsent::GloballyOff => Failure::Protected("governor off".into()),
        Unsent::Barrier => Failure::Error {
            code: "START_BARRIER_FAILED".into(),
            reclaimed_bytes: None,
        },
    };
    fail(ctx, rows, failure, tally).await;
}

/// REVALIDATED then DELETING for rows still matching; changed rows fail.
async fn begin(
    ctx: &Ctx<'_>,
    rows: Vec<Claimed>,
    tally: &Mutex<Tally>,
) -> Result<Vec<Claimed>, &'static str> {
    let (fresh, changed): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| {
        native::identity(&r.record) == Identity::Matches
            && native::group_of(r.record.process.pid) == r.group
    });
    if !changed.is_empty() {
        let failure = Failure::Protected(PROTECTION_IDENTITY_CHANGED.into());
        fail(ctx, &changed, failure, tally).await;
    }
    let states: Vec<(String, GcState)> =
        fresh.iter().map(|r| (r.row_id.clone(), r.state)).collect();
    let now = ctx.now;
    let started: Vec<Result<(), String>> = ctx
        .store(move |c| {
            let mut started = Vec::new();
            for (id, state) in &states {
                if *state == GcState::Claimed
                    && !outcomes::revalidation(c, id, outcomes::next_attempt(c, id)?, now)?
                {
                    started.push(Err("CLAIM_LOST".to_owned()));
                    continue;
                }
                // The kind's own switch is read again with the master gate.
                if let OwnedGate::RecordOnly(reason) | OwnedGate::Closed(reason) =
                    owned::gate(c, SweepKind::Process)?
                {
                    ledger::fail(c, id, &Failure::Protected(reason.into()), now)?;
                    started.push(Err(reason.to_owned()));
                    continue;
                }
                started.push(match ledger::deleting(c, id, now)? {
                    Claim::Claimed => Ok(()),
                    Claim::Gated(gate) => {
                        let reason = match gate {
                            Gate::GovernorOff => "governor off",
                            Gate::SweeperOff => "sweeper off",
                            Gate::ScanOnly | Gate::Allowed => "scan only",
                        };
                        ledger::fail(c, id, &Failure::Protected(reason.into()), now)?;
                        Err(reason.to_owned())
                    }
                    Claim::Lost => Err("CLAIM_LOST".to_owned()),
                });
            }
            Ok(started)
        })
        .await?;
    let mut ready = Vec::new();
    for (row, outcome) in fresh.into_iter().zip(started) {
        match outcome {
            Ok(()) => ready.push(row),
            Err(_) => Tally::add(tally, |t| t.failed += 1),
        }
    }
    Ok(ready)
}

/// Terminate the rows this pass claimed (and rows left claimed earlier).
pub(super) async fn start(
    ctx: &Ctx<'_>,
    claimed: Vec<Claimed>,
    tally: &Mutex<Tally>,
) -> Result<(), &'static str> {
    if claimed.is_empty() {
        return Ok(());
    }
    let ready = begin(ctx, claimed, tally).await?;
    for (target, rows) in units(ready) {
        if let Err(why) = send(
            ctx,
            &target,
            &rows,
            ("TERM", libc::SIGTERM),
            Point::ReaperTerm,
        )
        .await
        {
            unsent(ctx, &rows, why, tally).await;
            continue;
        }
        let records: Vec<Recorded> = rows.iter().map(|r| r.record.clone()).collect();
        if native::wait_ended(&records, group(&target), TERM_WAIT).await {
            verified(ctx, &rows, tally).await?;
        }
    }
    Ok(())
}

/// Continue rows an earlier pass left in flight: confirm an end, or after
/// the grace re-verify and force-kill a survivor.
pub(super) async fn resume(
    ctx: &Ctx<'_>,
    rows: Vec<Claimed>,
    tally: &Mutex<Tally>,
) -> Result<(), &'static str> {
    let (deleting, claimed): (Vec<_>, Vec<_>) =
        rows.into_iter().partition(|r| r.state == GcState::Deleting);
    start(ctx, claimed, tally).await?;
    let (mut ended, mut alive, mut changed) = (Vec::new(), Vec::new(), Vec::new());
    for row in deleting {
        match native::identity(&row.record) {
            Identity::Gone => ended.push(row),
            Identity::Changed => changed.push(row),
            Identity::Indeterminate => (),
            Identity::Matches => alive.push(row),
        }
    }
    if !changed.is_empty() {
        let failure = Failure::Protected(PROTECTION_IDENTITY_CHANGED.into());
        fail(ctx, &changed, failure, tally).await;
    }
    if !ended.is_empty() {
        verified(ctx, &ended, tally).await?;
    }
    let due: Vec<Claimed> = alive
        .into_iter()
        .filter(|r| ctx.now.saturating_sub(r.since_ms) >= TERM_GRACE_MS)
        .collect();
    for (target, rows) in units(due) {
        // The kind's gate is read again before each SIGKILL unit: with the
        // switch OFF, scan-only ON or a master switch OFF, a survivor of its
        // SIGTERM is not force-killed and fails with the reason.
        match ctx.store(|c| owned::gate(c, SweepKind::Process)).await {
            Ok(OwnedGate::Allowed) => {}
            Ok(OwnedGate::RecordOnly(reason) | OwnedGate::Closed(reason)) => {
                fail(ctx, &rows, Failure::Protected(reason.into()), tally).await;
                continue;
            }
            // Unreadable: nothing is sent; the row stays DELETING.
            Err(_) => continue,
        }
        if let Err(why) = send(
            ctx,
            &target,
            &rows,
            ("KILL", libc::SIGKILL),
            Point::ReaperKill,
        )
        .await
        {
            unsent(ctx, &rows, why, tally).await;
            continue;
        }
        let records: Vec<Recorded> = rows.iter().map(|r| r.record.clone()).collect();
        if native::wait_ended(&records, group(&target), KILL_WAIT).await {
            verified(ctx, &rows, tally).await?;
        } else {
            let failure = Failure::Error {
                code: "TERMINATION_UNCONFIRMED".into(),
                reclaimed_bytes: None,
            };
            fail(ctx, &rows, failure, tally).await;
        }
    }
    Ok(())
}
