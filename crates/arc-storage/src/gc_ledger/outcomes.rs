//! The single GC outcome recording point (conversation-cache contract,
//! wave 1). Signatures are frozen; Lane C owns the internals.
//!
//! Every lane records a protected skip, a pre-delete revalidation attempt, a
//! real delete's measured reclaim and a validator or delete failure only
//! through these functions, so no lane counts a metric itself:
//!
//! - [`skipped_protected`]: one `gc.candidate.protected` audit row per skip
//!   ([`METRIC_SKIPPED_PROTECTED`], MET-030). A proceeding delete writes none.
//! - [`revalidation`]: CLAIMED -> REVALIDATED for one attempt; Lane C adds
//!   one [`AUDIT_REVALIDATED`] row per attempt (SAFE-012).
//! - [`reclaimed`]: DELETING -> VERIFIED with the measured before/after
//!   allocated bytes of a real delete ([`METRIC_RECLAIMED_ALLOCATED`],
//!   MET-019). Scan-only candidates never reach it.
//! - [`failed`]: a validator failure or delete error ends FAILED and keeps
//!   the candidate (SAFE-010).
//!
//! Lane C: every validator decision on a claimed row is recorded as one
//! [`AUDIT_REVALIDATED`] row `{attempt, decision}` with `decision` one of
//! `proceed`, `cancel` (a protection, with its `reason`) or `fail` (a
//! validator error, with its `code`). Attempts are numbered per ledger row
//! from 1, so a retry on a later pass is the next number and its record
//! names the checks it re-ran on current state (SAFE-012, NFR-026). A
//! validator failure touched nothing, so it is re-evaluated by the next pass
//! instead of waiting for the delete backoff ([`super::MAX_ATTEMPTS`] still
//! ends it). [`reclaimed`] and a partial [`failed`] write their measured
//! before/after amounts into the delete audit row; [`reclaimed_allocated_bytes`]
//! sums only those, so an estimated reclaim (Docker, a process) and a
//! scan-only candidate never count.
use super::{
    audit_row, get,
    transitions::{fail_with, verified_with, Detail},
    Class, Failure, LedgerRow, Severity,
};
use crate::jobs::{JobError, JobResult};
use arc_ipc::sweep::{owned::VALIDATOR_ERRORS, GcState};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub use arc_ipc::sweep::metrics::{METRIC_RECLAIMED_ALLOCATED, METRIC_SKIPPED_PROTECTED};
/// The audit class of one revalidation attempt.
pub const AUDIT_REVALIDATED: &str = crate::audit::Class::GcCandidateRevalidated.as_str();
/// The recorded decisions of one attempt.
pub const DECISION_PROCEED: &str = "proceed";
pub const DECISION_CANCEL: &str = "cancel";
pub const DECISION_FAIL: &str = "fail";

/// Measured allocated bytes of one resource before and after a real delete.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Measured {
    pub before_allocated: u64,
    pub after_allocated: u64,
}
impl Measured {
    /// The reclaimed allocated bytes; never negative.
    pub const fn reclaimed(self) -> u64 {
        self.before_allocated.saturating_sub(self.after_allocated)
    }
    fn json(self) -> Value {
        json!({
            "reclaimed_bytes": self.reclaimed(),
            "measured": {
                "before_allocated": self.before_allocated,
                "after_allocated": self.after_allocated,
            },
        })
    }
}

fn recorded_attempts(connection: &Connection, id: &str) -> JobResult<u32> {
    let count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM audit_events WHERE event_type=?1 AND entity_id=?2",
        params![AUDIT_REVALIDATED, id],
        |r| r.get(0),
    )?;
    u32::try_from(count).map_err(|_| JobError::StorageFailure)
}

/// The number of the next revalidation attempt of row `id` (from 1).
pub fn next_attempt(connection: &Connection, id: &str) -> JobResult<u32> {
    Ok(recorded_attempts(connection, id)?.saturating_add(1))
}

/// The attempt a decision on `row` belongs to: a CLAIMED row starts the
/// next attempt; a REVALIDATED or DELETING row is still in its last one.
fn attempt_of(connection: &Connection, row: &LedgerRow) -> JobResult<u32> {
    let recorded = recorded_attempts(connection, &row.id)?;
    Ok(if row.state == GcState::Claimed {
        recorded.saturating_add(1)
    } else {
        recorded.max(1)
    })
}

fn decision(
    connection: &Connection,
    row: &LedgerRow,
    attempt: u32,
    extra: Value,
    now: u64,
) -> JobResult<()> {
    let mut payload = json!({"attempt": attempt});
    if let (Value::Object(target), Value::Object(source)) = (&mut payload, extra) {
        target.extend(source);
    }
    audit_row(
        connection,
        Class::GcCandidateRevalidated,
        Severity::Info,
        row,
        payload,
        now,
    )
}

fn in_savepoint<T>(connection: &Connection, f: impl FnOnce() -> JobResult<T>) -> JobResult<T> {
    super::atomic(connection, f)
}

/// Record a protected skip of row `id` with `reason` (an `owned::REASONS`
/// or project protection phrase). A DISCOVERED or ELIGIBLE row returns to
/// DISCOVERED; a claimed row records the attempt's `cancel` decision and
/// ends FAILED, re-evaluated by the next pass. Each skip writes one
/// `gc.candidate.protected` row.
pub fn skipped_protected(
    connection: &Connection,
    id: &str,
    reason: &str,
    now: u64,
) -> JobResult<LedgerRow> {
    in_savepoint(connection, || {
        let row = get(connection, id)?.ok_or(JobError::InvalidRequest)?;
        if matches!(row.state, GcState::Discovered | GcState::Eligible) {
            return super::protect(connection, id, reason, now);
        }
        if row.state.in_flight() {
            let attempt = attempt_of(connection, &row)?;
            let extra = json!({"decision": DECISION_CANCEL, "reason": reason});
            decision(connection, &row, attempt, extra, now)?;
        }
        super::fail(connection, id, &Failure::Protected(reason.to_owned()), now)
    })
}

/// One pre-delete revalidation attempt that passed every check on current
/// state (`attempt` from [`next_attempt`], counted per ledger row from 1):
/// CLAIMED -> REVALIDATED with its `proceed` record. A DELETING row resumed
/// after a restart records the re-run checks without a transition.
pub fn revalidation(connection: &Connection, id: &str, attempt: u32, now: u64) -> JobResult<bool> {
    if attempt == 0 {
        return Err(JobError::InvalidRequest);
    }
    in_savepoint(connection, || {
        let Some(row) = get(connection, id)? else {
            return Ok(false);
        };
        let resumed = row.state == GcState::Deleting;
        if !resumed && !super::revalidated(connection, id, now)? {
            return Ok(false);
        }
        let row = get(connection, id)?.ok_or(JobError::InvalidRequest)?;
        let extra = json!({"decision": DECISION_PROCEED, "resumed": resumed});
        decision(connection, &row, attempt, extra, now)?;
        Ok(true)
    })
}

/// A real delete finished: record its measured reclaim.
pub fn reclaimed(
    connection: &Connection,
    id: &str,
    measured: Measured,
    now: u64,
) -> JobResult<LedgerRow> {
    verified_with(connection, id, measured.reclaimed(), measured.json(), now)
}

/// A validator failure (`owned::VALIDATOR_ERRORS`) or delete error `code`;
/// `partial` is the measured reclaim of a partial delete, if any. A
/// validator failure records the attempt's `fail` decision first.
pub fn failed(
    connection: &Connection,
    id: &str,
    code: &str,
    partial: Option<Measured>,
    now: u64,
) -> JobResult<LedgerRow> {
    let failure = Failure::Error {
        code: code.to_owned(),
        reclaimed_bytes: partial.map(Measured::reclaimed),
    };
    let validator = VALIDATOR_ERRORS.contains(&code);
    in_savepoint(connection, || {
        let row = get(connection, id)?.ok_or(JobError::InvalidRequest)?;
        if validator && row.state.in_flight() {
            let attempt = attempt_of(connection, &row)?;
            let extra = json!({"decision": DECISION_FAIL, "code": code});
            decision(connection, &row, attempt, extra, now)?;
        }
        let detail = Detail {
            extra: partial.map(Measured::json),
            retry_next_pass: validator,
        };
        fail_with(connection, id, &failure, detail, now)
    })
}

/// `gc.skipped.protected` (MET-030): one per protected-skip audit row of a
/// GC ledger row of any Sweeper kind; a proceeding delete writes none.
/// Phase 1 Process Reaper decision rows (no ledger kind) are not GC skips.
pub fn skipped_protected_count(connection: &Connection) -> JobResult<u64> {
    let count: i64 = connection.query_row(
        concat!(
            "SELECT COUNT(*) FROM audit_events a JOIN gc_operations g ON g.id=a.entity_id
             WHERE a.event_type=?1 AND ",
            crate::ledger_kind!("g"),
            " IS NOT NULL"
        ),
        [Class::GcCandidateProtected.as_str()],
        |r| r.get(0),
    )?;
    u64::try_from(count).map_err(|_| JobError::StorageFailure)
}

/// `gc.reclaimed.allocated_bytes` (MET-019): the measured before/after
/// reclaim of real deletes (completed, or partial before a failure) only.
pub fn reclaimed_allocated_bytes(connection: &Connection) -> JobResult<u64> {
    let total: i64 = connection.query_row(
        "SELECT COALESCE(SUM(json_extract(payload_redacted_json,'$.reclaimed_bytes')),0)
         FROM audit_events WHERE event_type IN (?1,?2)
         AND json_type(payload_redacted_json,'$.measured')='object'",
        [
            Class::GcDeleteCompleted.as_str(),
            Class::GcDeleteFailed.as_str(),
        ],
        |r| r.get(0),
    )?;
    u64::try_from(total).map_err(|_| JobError::StorageFailure)
}

/// The recording point (Lane C): per-attempt decisions, the validator
/// retry policy, and the two metric reads.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::gc_ledger::{claim, deleting, discover, eligible, tests::TempDb, Candidate, Claim};
    use arc_ipc::sweep::{owned, SweepKind};

    fn candidate(kind: SweepKind, identity: &str) -> Candidate {
        Candidate {
            kind,
            resource_type: format!("{}_fixture", kind.as_str()),
            resource_identity: identity.into(),
            canonical_path: Some(format!("/fixture/{identity}")),
            canonical_file_identity: Some("1:2".into()),
            ownership_level: "PROVEN".into(),
            ownership_evidence: "managed birth".into(),
            gc_reason: "abandoned".into(),
            catalogue_class: "agent worktree".into(),
            masked_path: format!("~/wts/{identity}"),
            last_activity_at_ms: Some(10),
            last_activity_evidence: "tree mtime".into(),
            estimated: false,
            estimated_bytes: Some(4096),
        }
    }

    fn claimed(c: &Connection, identity: &str, now: u64) -> String {
        let row = discover(c, &candidate(SweepKind::Worktree, identity), now)
            .unwrap()
            .row()
            .clone();
        assert!(eligible(c, &row.id, now).unwrap());
        assert_eq!(claim(c, &row.id, now).unwrap(), Claim::Claimed);
        row.id
    }

    fn decisions(c: &Connection, id: &str) -> Vec<(u64, String)> {
        c.prepare(
            "SELECT json_extract(payload_redacted_json,'$.attempt'),
                    json_extract(payload_redacted_json,'$.decision')
             FROM audit_events WHERE event_type='gc.candidate.revalidated' AND entity_id=?1
             ORDER BY rowid",
        )
        .unwrap()
        .query_map([id], |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    #[test]
    fn safe_012_each_attempt_is_numbered_and_a_validator_failure_is_retried_next_pass() {
        let mut db = TempDb::new("outcomes-attempts");
        let c = db.connection();
        let id = claimed(c, "a", 100);
        let code = owned::ERROR_VALIDATOR_TOOL_CRASHED;
        let row = failed(c, &id, code, None, 110).unwrap();
        assert_eq!(row.state, GcState::Failed);
        assert_eq!(row.attempt_count, 1);
        // Re-evaluated by the next pass, not after the delete backoff.
        assert_eq!(row.next_attempt_at_ms, Some(110));
        let again = discover(c, &candidate(SweepKind::Worktree, "a"), 111).unwrap();
        assert!(matches!(again, crate::gc_ledger::Discovery::Found(_)));
        assert!(eligible(c, &id, 111).unwrap());
        assert_eq!(claim(c, &id, 111).unwrap(), Claim::Claimed);
        assert_eq!(next_attempt(c, &id).unwrap(), 2);
        assert!(revalidation(c, &id, 2, 112).unwrap());
        assert_eq!(
            decisions(c, &id),
            [(1, "fail".to_owned()), (2, "proceed".to_owned())]
        );
        assert!(revalidation(c, &id, 0, 113).is_err());
        // A delete error (not a validator code) keeps the backoff.
        assert_eq!(deleting(c, &id, 113).unwrap(), Claim::Claimed);
        let row = failed(c, &id, "GIT_FAILED", None, 114).unwrap();
        assert!(row.next_attempt_at_ms.unwrap() > 114);
        assert_eq!(decisions(c, &id).len(), 2, "no decision for a delete error");
    }

    #[test]
    fn nfr_026_a_cancel_after_claim_is_recorded_and_counted_a_proceed_is_not() {
        let mut db = TempDb::new("outcomes-cancel");
        let c = db.connection();
        let kept = claimed(c, "kept", 100);
        let row = skipped_protected(c, &kept, owned::PROTECTION_PATH_CHANGED, 101).unwrap();
        assert_eq!(row.state, GcState::Failed);
        assert_eq!(decisions(c, &kept), [(1, "cancel".to_owned())]);
        assert_eq!(skipped_protected_count(c).unwrap(), 1);
        let gone = claimed(c, "gone", 102);
        assert!(revalidation(c, &gone, next_attempt(c, &gone).unwrap(), 103).unwrap());
        assert_eq!(deleting(c, &gone, 104).unwrap(), Claim::Claimed);
        let measured = Measured {
            before_allocated: 8192,
            after_allocated: 0,
        };
        reclaimed(c, &gone, measured, 105).unwrap();
        assert_eq!(skipped_protected_count(c).unwrap(), 1, "a delete adds none");
        assert_eq!(reclaimed_allocated_bytes(c).unwrap(), 8192);
    }

    #[test]
    fn met_019_only_measured_reclaims_count_and_a_partial_one_does() {
        let mut db = TempDb::new("outcomes-measured");
        let c = db.connection();
        // An estimated reclaim through the plain transition does not count.
        let estimated = claimed(c, "docker", 100);
        assert!(super::super::revalidated(c, &estimated, 101).unwrap());
        assert_eq!(deleting(c, &estimated, 101).unwrap(), Claim::Claimed);
        super::super::verified(c, &estimated, 1000, 102).unwrap();
        assert_eq!(reclaimed_allocated_bytes(c).unwrap(), 0);
        let partial = claimed(c, "partial", 103);
        assert!(revalidation(c, &partial, 1, 104).unwrap());
        assert_eq!(deleting(c, &partial, 104).unwrap(), Claim::Claimed);
        let measured = Measured {
            before_allocated: 5000,
            after_allocated: 1000,
        };
        failed(c, &partial, "PARTIALLY_REMOVED", Some(measured), 105).unwrap();
        assert_eq!(reclaimed_allocated_bytes(c).unwrap(), 4000);
        // A scan-stage protection writes a skip row but no decision.
        let row = discover(c, &candidate(SweepKind::Browser, "p"), 106).unwrap();
        skipped_protected(c, &row.row().id, "personal browser profile", 106).unwrap();
        assert_eq!(skipped_protected_count(c).unwrap(), 1);
        assert!(decisions(c, &row.row().id).is_empty());
    }
}
