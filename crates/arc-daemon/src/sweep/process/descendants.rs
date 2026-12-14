//! Launch descendants that outlived their closed session (SRS 12.6 kill
//! rules 1-4; owned-resources Lane C).
//!
//! A recorded `launch_process` is a candidate only when all of these hold,
//! each read fresh in this pass:
//! 1. its ownership is PROVEN by a launch birth (else `ownership_unverified`);
//! 2. PID, start time, UID and executable match the birth record (else
//!    `identity changed`, never signalled; a process that ended on its own
//!    is released);
//! 3. it is still in the recorded process group, the group's leader (the
//!    agent) is gone, and the group is not a terminal foreground (else
//!    `ownership_unverified` or `owner session active`);
//! 4. the owner session's close was recorded at least the ten-minute grace
//!    ago (else `owner session active`);
//! 5. no other lease references it (else `shared lease`).
//!
//! An executable rewritten after the process started (an older version) is
//! a ranking signal only: such candidates are handled first, and nothing is
//! ever signalled because of it.
use super::{
    native::{self, Identity, Recorded},
    store::{self, Launch, LAUNCH_PROCESS},
    terminate::{self, Claimed},
    Ctx, Mode, Tally, KIND, SESSION_GRACE_MS,
};
use crate::sweep::owned::OwnedGate;
use arc_ipc::sweep::{
    birth::LEVEL_PROVEN,
    owned::{
        PROTECTION_IDENTITY_CHANGED, PROTECTION_OWNERSHIP_UNVERIFIED,
        PROTECTION_OWNER_SESSION_ACTIVE, PROTECTION_PROCESSES_OFF, PROTECTION_SHARED_LEASE,
    },
    GcState,
};
use arc_storage::{
    gc_ledger::{self as ledger, observation::Member, Candidate, Claim, Discovery},
    jobs::JobResult,
};
use rusqlite::Connection;
use std::sync::Mutex;

/// The decision of one recorded descendant in this pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Its owner session (or another session sharing the resource) still
    /// holds an ACTIVE lease: the reaper does not judge a child whose birth
    /// belongs to a running session. No ledger row and no candidate count;
    /// the next pass reads it again.
    Held,
    /// Claimed or deleting earlier: the termination continues.
    InFlight,
    /// Its process ended on its own.
    Gone,
    /// Unreadable now; decided by a later pass.
    Wait,
    Protect(&'static str),
    Eligible {
        bytes: Option<u64>,
        older: bool,
    },
}

pub(super) fn recorded(l: &Launch) -> Recorded {
    Recorded {
        process: l.process.clone(),
        uid: l.uid,
        executable: l.executable.clone(),
        file_identity: l.file_identity.clone(),
    }
}

/// Rules 1-5 on fresh native evidence.
pub(super) fn verdict(l: &Launch, now: u64) -> Verdict {
    if l.ledger.as_ref().is_some_and(|row| row.state.in_flight()) {
        return Verdict::InFlight;
    }
    if l.ownership_level != LEVEL_PROVEN || l.source != "launch" {
        return Verdict::Protect(PROTECTION_OWNERSHIP_UNVERIFIED);
    }
    let record = recorded(l);
    match native::identity(&record) {
        Identity::Matches => (),
        Identity::Gone => return Verdict::Gone,
        Identity::Changed => return Verdict::Protect(PROTECTION_IDENTITY_CHANGED),
        Identity::Indeterminate => return Verdict::Wait,
    }
    let Some(group) = l.group else {
        return Verdict::Protect(PROTECTION_OWNERSHIP_UNVERIFIED);
    };
    // A child that broke from the recorded group has no owned scope.
    if native::group_of(l.process.pid) != Some(group) {
        return Verdict::Protect(PROTECTION_OWNERSHIP_UNVERIFIED);
    }
    let leader_alive = arc_core::process_identity::process_is_alive(group);
    let closed = l
        .closed_at_ms
        .filter(|closed| now.saturating_sub(*closed) >= SESSION_GRACE_MS);
    if leader_alive || closed.is_none() {
        return Verdict::Protect(PROTECTION_OWNER_SESSION_ACTIVE);
    }
    // The session's own lease is released when it closes, so an ACTIVE one
    // means the close is not settled yet: judge nothing this pass.
    if l.owned_by_an_active_lease() {
        return Verdict::Held;
    }
    match native::foreground(&l.process) {
        Some(false) => (),
        Some(true) => return Verdict::Protect(PROTECTION_OWNER_SESSION_ACTIVE),
        None => return Verdict::Wait,
    }
    if l.other_leases > 0 {
        return Verdict::Protect(PROTECTION_SHARED_LEASE);
    }
    Verdict::Eligible {
        bytes: native::resident_bytes(l.process.pid),
        older: native::older_version(&record),
    }
}

fn masked(l: &Launch) -> String {
    let name = l
        .executable
        .as_deref()
        .and_then(|path| path.rsplit('/').next())
        .filter(|name| !name.is_empty())
        .unwrap_or("process");
    format!("{name} · pid {}", l.process.pid)
}

fn candidate(l: &Launch, bytes: Option<u64>, older: bool) -> Candidate {
    let mut evidence = match l.closed_at_ms {
        Some(_) => "launch session closed".to_owned(),
        None => "launch session open".to_owned(),
    };
    if older {
        evidence.push_str("; older executable version (ranking only)");
    }
    Candidate {
        kind: KIND,
        resource_type: LAUNCH_PROCESS.into(),
        resource_identity: l.resource_identity.clone(),
        canonical_path: l.executable.clone(),
        canonical_file_identity: l.file_identity.clone(),
        ownership_level: l.ownership_level.clone(),
        ownership_evidence: "arcctl launch birth: PID, start time, UID, executable, process group"
            .into(),
        gc_reason: "orphan process".into(),
        catalogue_class: "orphan_process".into(),
        masked_path: masked(l),
        last_activity_at_ms: l.closed_at_ms,
        last_activity_evidence: evidence,
        estimated: true,
        estimated_bytes: bytes,
    }
}

/// What the recording transaction returns.
type RecordedPass = (Vec<Claimed>, Tally);

/// Record every verdict, freeze the observation members and, in a sweep
/// under an open gate, claim the eligible ones, in one transaction.
fn record(
    c: &mut Connection,
    decided: Vec<(Launch, Verdict)>,
    mode: Mode,
    gate: OwnedGate,
    now: u64,
) -> JobResult<RecordedPass> {
    let tx = c.transaction()?;
    let (mut claimed, mut tally) = (Vec::new(), Tally::default());
    for (l, verdict) in decided {
        if let (Some(lease), Some(closed)) = (&l.owner_lease, l.closed_at_ms) {
            store::end_owner_lease(&tx, lease, closed)?;
        }
        let (bytes, older, protection) = match verdict {
            Verdict::Gone => {
                store::settle(&tx, &l.resource_id, "RELEASED")?;
                continue;
            }
            Verdict::Held | Verdict::Wait | Verdict::InFlight => continue,
            Verdict::Protect(reason) => (None, false, Some(reason)),
            Verdict::Eligible { bytes, older } => (bytes, older, None),
        };
        let protection = match (protection, gate) {
            (None, OwnedGate::RecordOnly(PROTECTION_PROCESSES_OFF)) => {
                Some(PROTECTION_PROCESSES_OFF)
            }
            (protection, _) => protection,
        };
        let row = match ledger::discover(&tx, &candidate(&l, bytes, older), now)? {
            Discovery::Found(row) | Discovery::Refreshed(row) => row,
            _ => continue,
        };
        tally.candidates += 1;
        if let Some(reason) = protection {
            let row = ledger::protect(&tx, &row.id, reason, now)?;
            tally.members.extend(Member::frozen(&row));
            tally.protected += 1;
            continue;
        }
        if !ledger::eligible(&tx, &row.id, now)? {
            continue;
        }
        tally
            .members
            .extend(ledger::get(&tx, &row.id)?.as_ref().and_then(Member::frozen));
        if mode == Mode::Scan {
            continue;
        }
        if gate != OwnedGate::Allowed {
            tally.scan_only = true;
            continue;
        }
        match ledger::claim(&tx, &row.id, now)? {
            Claim::Claimed => claimed.push(Claimed::new(&l, row.id, bytes)),
            Claim::Gated(_) => tally.scan_only = true,
            Claim::Lost => {}
        }
    }
    tx.commit()?;
    Ok((claimed, tally))
}

/// One pass over the recorded launch descendants.
pub(super) async fn pass(ctx: &Ctx<'_>, tally: &Mutex<Tally>) -> Result<(), &'static str> {
    let now = ctx.now;
    let launches = ctx.store(move |c| store::launches(c, now)).await?;
    let mut decided: Vec<(Launch, Verdict)> = launches
        .into_iter()
        .map(|l| {
            let verdict = verdict(&l, now);
            (l, verdict)
        })
        .collect();
    // Ranking only: an older executable version is handled first.
    decided.sort_by_key(|(_, verdict)| !matches!(verdict, Verdict::Eligible { older: true, .. }));
    let resume: Vec<Claimed> = decided
        .iter()
        .filter(|(_, verdict)| *verdict == Verdict::InFlight)
        .filter_map(|(l, _)| Claimed::resumed(l))
        .collect();
    let (mode, gate) = (ctx.mode, ctx.gate);
    let (claimed, found) = ctx
        .store(move |c| record(c, decided, mode, gate, now))
        .await?;
    Tally::add(tally, |t| {
        t.candidates += found.candidates;
        t.protected += found.protected;
        t.scan_only |= found.scan_only;
        t.members.extend(found.members);
    });
    if ctx.mode == Mode::Scan {
        return Ok(());
    }
    terminate::start(ctx, claimed, tally).await?;
    terminate::resume(ctx, resume, tally).await
}

impl Claimed {
    fn new(l: &Launch, row_id: String, bytes: Option<u64>) -> Self {
        Self {
            row_id,
            resource_id: l.resource_id.clone(),
            record: recorded(l),
            group: l.group,
            bytes: bytes.unwrap_or(0),
            state: GcState::Claimed,
            since_ms: 0,
        }
    }

    /// A row left claimed or deleting by an earlier pass.
    fn resumed(l: &Launch) -> Option<Self> {
        let row = l.ledger.as_ref()?;
        Some(Self {
            row_id: row.id.clone(),
            resource_id: l.resource_id.clone(),
            record: recorded(l),
            group: l.group,
            bytes: row.estimated_bytes.unwrap_or(0),
            state: row.state,
            since_ms: row.updated_at_ms,
        })
    }
}
