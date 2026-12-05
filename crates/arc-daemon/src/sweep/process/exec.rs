//! The managed-exec Reaper's decisions on the `process` ledger (owned-
//! resources contract: the process kind claims its ledger row on the
//! Reaper's existing `MANAGED_PROCESS` resource row, no second resource
//! row; the Reaper decisions stay the only source of
//! `gc.process.terminated`).
//!
//! The Reaper validates, claims (its fenced TERMINATING decision), asks the
//! wrapper and records outcomes exactly as before. In sweep mode each step
//! is mirrored here: a protection becomes `gc.candidate.protected` with the
//! shared reason, [`begin`] takes ELIGIBLE -> CLAIMED -> REVALIDATED ->
//! DELETING right before the Reaper's own claim (the kind's switch and
//! `sweeper.scan_only` are read in that transaction), a confirmed exit is
//! VERIFIED and a failed request FAILED.
use super::{native, Ctx, Tally, KIND};
use crate::sweep::owned::{self, OwnedGate};
use arc_ipc::{
    jobs::JobId,
    sweep::owned::{
        PROTECTION_IDENTITY_CHANGED, PROTECTION_OWNERSHIP_UNVERIFIED,
        PROTECTION_OWNER_SESSION_ACTIVE, PROTECTION_PROCESSES_OFF, PROTECTION_SHARED_LEASE,
    },
};
use arc_storage::{
    gc_ledger::{self as ledger, observation::Member, Candidate, Claim, Discovery, Failure},
    jobs::{JobError, JobResult},
    reaper::{DecisionState, RESOURCE_TYPE},
};
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::Mutex;

/// The Reaper's reason when this kind's switch is OFF.
pub(crate) const GATE_PROCESSES_OFF: &str = "SWEEPER_PROCESSES_OFF";
/// The Reaper's reason while `sweeper.scan_only` is ON.
pub(crate) const GATE_SCAN_ONLY: &str = "SCAN_ONLY";
/// The Reaper's reason when the ledger claim was not won.
pub(crate) const GATE_CLAIM_LOST: &str = "LEDGER_CLAIM_LOST";
/// The Reaper's reason when a master switch closed the kind's gate (or it
/// could not be read) before an escalation.
pub(crate) const GATE_CLOSED: &str = "SWEEPER_GATE_CLOSED";

/// What one Reaper decision does to the ledger row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Protect(&'static str),
    /// Every condition held (a scan records it ELIGIBLE).
    Eligible,
    Verified,
    Failed(&'static str),
    None,
}

/// The shared protection reason of a Reaper decision.
pub(crate) fn step(state: DecisionState, reason: &'static str) -> Step {
    match (state, reason) {
        (DecisionState::Reclaimed, _) => Step::Verified,
        (DecisionState::PartialFailure, _) => Step::Failed(reason),
        (DecisionState::Terminating, _) => Step::None,
        (
            _,
            "SESSION_ACTIVE"
            | "SESSION_GRACE_PENDING"
            | "SESSION_END_UNRECORDED"
            | "SESSION_INDETERMINATE"
            | "FOREGROUND"
            | "FOREGROUND_INDETERMINATE"
            | "PROTECTED"
            | "WRAPPER_FOREGROUND",
        ) => Step::Protect(PROTECTION_OWNER_SESSION_ACTIVE),
        (_, "ACTIVE_REFERENCE") => Step::Protect(PROTECTION_SHARED_LEASE),
        (_, "IDENTITY_MISMATCH" | "RECORD_MISMATCH" | "WRAPPER_IDENTITY_MISMATCH") => {
            Step::Protect(PROTECTION_IDENTITY_CHANGED)
        }
        (
            _,
            "UNKNOWN_OWNERSHIP"
            | "OWNERSHIP_UNVERIFIED"
            | "INSUFFICIENT_AUTHORITY"
            | "SUPERVISOR_MISSING",
        ) => Step::Protect(PROTECTION_OWNERSHIP_UNVERIFIED),
        (
            _,
            "GOVERNOR_OFF"
            | "JOB_COMPLETED"
            | "PROCESS_MISSING"
            | "IDENTITY_INDETERMINATE"
            | GATE_PROCESSES_OFF
            | GATE_SCAN_ONLY
            | GATE_CLAIM_LOST
            | GATE_CLOSED,
        ) => Step::None,
        _ => Step::Failed(reason),
    }
}

/// The child a decision is about: its PID (for the resident size) and the
/// older-version ranking signal.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Child {
    pub pid: Option<u32>,
    pub older: bool,
}

fn resource_id(job: &JobId) -> String {
    format!("process:{}", job.as_str())
}

/// The ledger candidate on the Reaper's own resource row.
fn candidate(
    c: &Connection,
    job: &JobId,
    bytes: Option<u64>,
    older: bool,
) -> JobResult<Option<Candidate>> {
    let row: Option<(Option<String>, Option<String>, String)> = c
        .query_row(
            "SELECT canonical_path,canonical_file_identity,ownership_level FROM resource_objects
             WHERE id=?1 AND resource_type=?2",
            params![resource_id(job), RESOURCE_TYPE],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((path, file, level)) = row else {
        return Ok(None);
    };
    let child: Option<i64> = c
        .query_row(
            "SELECT child_pid FROM job_lifecycle WHERE job_id=?1",
            [job.as_str()],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let name = path
        .as_deref()
        .and_then(|p| p.rsplit('/').next())
        .filter(|n| !n.is_empty())
        .unwrap_or("process")
        .to_owned();
    let masked_path = match child {
        Some(pid) => format!("{name} · pid {pid}"),
        None => name,
    };
    Ok(Some(Candidate {
        kind: KIND,
        resource_type: RESOURCE_TYPE.into(),
        resource_identity: job.as_str().into(),
        canonical_path: path,
        canonical_file_identity: file,
        ownership_level: level,
        ownership_evidence: "managed exec child: wrapper-verified PID, start time, UID, executable"
            .into(),
        gc_reason: "orphan process".into(),
        catalogue_class: "agent_child".into(),
        masked_path,
        last_activity_at_ms: None,
        last_activity_evidence: if older {
            "managed exec child; older executable version (ranking only)".into()
        } else {
            "managed exec child".into()
        },
        estimated: true,
        estimated_bytes: bytes,
    }))
}

/// Discover (or refresh) the row; `None` when it is in flight or backing off.
fn discovered(c: &Connection, candidate: &Candidate, now: u64) -> JobResult<Option<String>> {
    Ok(match ledger::discover(c, candidate, now)? {
        Discovery::Found(row) | Discovery::Refreshed(row) => Some(row.id),
        _ => None,
    })
}

fn in_flight(c: &Connection, job: &JobId) -> JobResult<Option<ledger::LedgerRow>> {
    Ok(ledger::find(c, RESOURCE_TYPE, job.as_str())?.filter(|row| row.state.in_flight()))
}

/// Apply one step; returns the frozen member and whether it was protected.
fn apply(
    c: &mut Connection,
    job: &JobId,
    step: Step,
    child: Child,
    bytes: Option<u64>,
    now: u64,
) -> JobResult<(Option<Member>, Step)> {
    let tx = c.transaction()?;
    let flying = in_flight(&tx, job)?;
    let mut member = None;
    match (step, flying) {
        (Step::Protect(reason), Some(row)) => {
            ledger::fail(&tx, &row.id, &Failure::Protected(reason.into()), now)?;
        }
        (Step::Failed(code), Some(row)) => {
            let failure = Failure::Error {
                code: code.into(),
                reclaimed_bytes: None,
            };
            ledger::fail(&tx, &row.id, &failure, now)?;
        }
        (Step::Verified, Some(row)) if row.state == arc_ipc::sweep::GcState::Deleting => {
            ledger::verified(&tx, &row.id, row.estimated_bytes.unwrap_or(0), now)?;
        }
        (Step::Protect(reason), None) => {
            if let Some(candidate) = candidate(&tx, job, bytes, child.older)? {
                if let Some(id) = discovered(&tx, &candidate, now)? {
                    member = Member::frozen(&ledger::protect(&tx, &id, reason, now)?);
                }
            }
        }
        (Step::Eligible, None) => {
            if let Some(candidate) = candidate(&tx, job, bytes, child.older)? {
                if let Some(id) = discovered(&tx, &candidate, now)? {
                    if ledger::eligible(&tx, &id, now)? {
                        member = ledger::get(&tx, &id)?.as_ref().and_then(Member::frozen);
                    }
                }
            }
        }
        _ => {}
    }
    tx.commit()?;
    Ok((member, step))
}

fn count(tally: &Mutex<Tally>, member: Option<Member>, step: Step) {
    Tally::add(tally, |t| match step {
        Step::Protect(_) => {
            t.candidates += 1;
            t.protected += 1;
            t.members.extend(member);
        }
        Step::Eligible => {
            t.candidates += 1;
            t.members.extend(member);
        }
        Step::Verified => t.terminated += 1,
        Step::Failed(_) => t.failed += 1,
        Step::None => {}
    });
}

/// Mirror one recorded Reaper decision (or a scan's assessment).
pub(crate) async fn mirror(
    ctx: &Ctx<'_>,
    job: &JobId,
    step: Step,
    child: Child,
    tally: &Mutex<Tally>,
) {
    if step == Step::None {
        return;
    }
    let bytes = child.pid.and_then(native::resident_bytes);
    let (job, now) = (job.clone(), ctx.now);
    if let Ok((member, step)) = ctx
        .store(move |c| apply(c, &job, step, child, bytes, now))
        .await
    {
        count(tally, member, step);
    }
}

/// Right before the Reaper's SIGKILL request: the kind's gate read again.
/// With the switch OFF, scan-only ON or a master switch OFF nothing is
/// requested and the row stays DELETING; a later pass under an open gate
/// continues the escalation, as a Governor OFF holds it.
pub(crate) async fn escalate(ctx: &Ctx<'_>) -> Result<(), &'static str> {
    match ctx.store(|c| owned::gate(c, KIND)).await {
        Ok(OwnedGate::Allowed) => Ok(()),
        Ok(OwnedGate::RecordOnly(PROTECTION_PROCESSES_OFF)) => Err(GATE_PROCESSES_OFF),
        Ok(OwnedGate::RecordOnly(_)) => Err(GATE_SCAN_ONLY),
        Ok(OwnedGate::Closed(_)) | Err(_) => Err(GATE_CLOSED),
    }
}

/// Right before the Reaper's own claim: ELIGIBLE -> CLAIMED -> REVALIDATED
/// -> DELETING under the kind's gate. `Err` is the Reaper reason to record
/// instead of a claim; nothing is requested then.
pub(crate) async fn begin(
    ctx: &Ctx<'_>,
    job: &JobId,
    child: Child,
    tally: &Mutex<Tally>,
) -> Result<(), &'static str> {
    let bytes = child.pid.and_then(native::resident_bytes);
    let (job, now) = (job.clone(), ctx.now);
    let outcome = ctx
        .store(move |c| {
            let tx = c.transaction()?;
            let candidate =
                candidate(&tx, &job, bytes, child.older)?.ok_or(JobError::InvalidRequest)?;
            let Some(id) = discovered(&tx, &candidate, now)? else {
                return Ok((Err(GATE_CLAIM_LOST), None));
            };
            let gate = owned::gate(&tx, KIND)?;
            if gate == OwnedGate::RecordOnly(PROTECTION_PROCESSES_OFF) {
                let row = ledger::protect(&tx, &id, PROTECTION_PROCESSES_OFF, now)?;
                tx.commit()?;
                return Ok((Err(GATE_PROCESSES_OFF), Member::frozen(&row)));
            }
            ledger::eligible(&tx, &id, now)?;
            let member = ledger::get(&tx, &id)?.as_ref().and_then(Member::frozen);
            // The claim reads `sweeper.scan_only` and the master switches;
            // a gated or lost claim leaves the row ELIGIBLE and listed.
            let result = match ledger::claim(&tx, &id, now)? {
                Claim::Claimed
                    if ledger::outcomes::revalidation(
                        &tx,
                        &id,
                        ledger::outcomes::next_attempt(&tx, &id)?,
                        now,
                    )? && ledger::deleting(&tx, &id, now)? == Claim::Claimed =>
                {
                    Ok(())
                }
                Claim::Gated(_) => Err(GATE_SCAN_ONLY),
                _ => Err(GATE_CLAIM_LOST),
            };
            tx.commit()?;
            Ok((result, member))
        })
        .await;
    match outcome {
        Ok((result, member)) => {
            let protected = result == Err(GATE_PROCESSES_OFF);
            Tally::add(tally, |t| {
                t.candidates += 1;
                t.protected += u64::from(protected);
                t.scan_only |= result == Err(GATE_SCAN_ONLY);
                t.members.extend(member);
            });
            result
        }
        Err(_) => Err(GATE_CLAIM_LOST),
    }
}

/// A completed child that was never claimed: stop tracking it without a
/// decision (its wrapper is gone; nothing can be signalled).
pub(crate) async fn release(ctx: &Ctx<'_>, job: &JobId) {
    let (job, now) = (job.clone(), ctx.now);
    let _ = ctx
        .store(move |c| {
            c.execute(
                "UPDATE resource_objects SET state='RELEASED' WHERE id=?1 AND state='TRACKED'",
                [resource_id(&job)],
            )?;
            c.execute(
                "UPDATE resource_leases SET state='ENDED',expires_at=?2 WHERE id=?1 AND state='ACTIVE'",
                params![format!("session:{}", job.as_str()), now as i64],
            )?;
            Ok(())
        })
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_reaper_reason_maps_to_one_shared_reason_or_ledger_step() {
        let blocked = DecisionState::Blocked;
        assert_eq!(
            step(DecisionState::Skipped, "SESSION_ACTIVE"),
            Step::Protect(PROTECTION_OWNER_SESSION_ACTIVE)
        );
        assert_eq!(
            step(blocked, "IDENTITY_MISMATCH"),
            Step::Protect(PROTECTION_IDENTITY_CHANGED)
        );
        assert_eq!(
            step(blocked, "UNKNOWN_OWNERSHIP"),
            Step::Protect(PROTECTION_OWNERSHIP_UNVERIFIED)
        );
        assert_eq!(
            step(DecisionState::Skipped, "ACTIVE_REFERENCE"),
            Step::Protect(PROTECTION_SHARED_LEASE)
        );
        assert_eq!(
            step(DecisionState::Reclaimed, "TERMINATION_CONFIRMED"),
            Step::Verified
        );
        assert_eq!(step(DecisionState::PartialFailure, "X"), Step::Failed("X"));
        assert_eq!(
            step(DecisionState::Terminating, "SIGTERM_REQUESTED"),
            Step::None
        );
        assert_eq!(step(blocked, GATE_SCAN_ONLY), Step::None);
        assert_eq!(
            step(blocked, "ENDPOINT_UNAVAILABLE"),
            Step::Failed("ENDPOINT_UNAVAILABLE")
        );
        for reason in [
            PROTECTION_OWNER_SESSION_ACTIVE,
            PROTECTION_IDENTITY_CHANGED,
            PROTECTION_OWNERSHIP_UNVERIFIED,
            PROTECTION_SHARED_LEASE,
        ] {
            assert!(arc_ipc::sweep::owned::REASONS.contains(&reason));
        }
    }
}
