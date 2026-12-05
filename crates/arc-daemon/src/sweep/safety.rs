//! The one GC safety validator (conversation-cache contract, wave 1). The
//! signature and [`Outcome`] are frozen; Lane C owns the internals.
//!
//! Every kind calls [`validate`] immediately before a delete's effect (after
//! CLAIMED, before REVALIDATED) and again on every retry, on current state
//! only. Its result is recorded through `arc_storage::gc_ledger::outcomes`:
//! [`Outcome::Proceed`] -> `revalidation`, [`Outcome::Protected`] ->
//! `skipped_protected`, [`Outcome::Failed`] -> `failed` (the row ends FAILED
//! and the candidate is kept, SAFE-010).
//!
//! The checks, in order, on current state only (no earlier result is
//! reused): the recorded identity must be present; the identity the lane
//! reads now must equal it; no other process may have its cwd or an open
//! file inside the resource (`project::inactivity::ProcessActivity`). The
//! check fails closed (ADR-008): an unreadable state, a missing identity, or
//! a configured git or tool child that crashes or runs past its bound
//! ([`tool_deadline`], the internal `tool_timeout_ms`) is
//! [`Outcome::Failed`], never a pass.
use super::project::inactivity::ProcessActivity;
use arc_ipc::sweep::{owned, SweepKind};
use arc_storage::gc_ledger::LedgerRow;
use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

/// The deadline of one configured git or tool child run by a validator
/// read: now plus the internal `tool_timeout_ms` (DEC-020: never a UI input).
pub(crate) fn tool_deadline() -> Instant {
    let limit = super::internal_limits::current().tool_timeout_ms;
    Instant::now() + Duration::from_millis(limit)
}

/// The io error a validator read returns for a failed tool child whose
/// runner reported `code`: a code ending in `TIMEOUT` is
/// `ErrorKind::TimedOut`, any other a crashed tool.
pub(crate) fn tool_error(code: &str) -> io::Error {
    let kind = if code.ends_with("TIMEOUT") {
        io::ErrorKind::TimedOut
    } else {
        io::ErrorKind::Other
    };
    io::Error::new(kind, code.to_owned())
}

/// The validator's decision for one attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Every check passed on current state.
    Proceed,
    /// A protection holds (an `owned::REASONS` phrase): a protected skip.
    Protected(&'static str),
    /// The validator itself failed (an `owned::VALIDATOR_ERRORS` code).
    Failed(&'static str),
}

/// What one attempt validates.
pub(crate) struct Subject<'a> {
    /// The kind of the resource (frozen field; every kind runs every check).
    #[allow(dead_code)]
    pub(crate) kind: SweepKind,
    /// The claimed ledger row (recorded identity, attempt count).
    pub(crate) row: &'a LedgerRow,
    /// The resource root whose holders are checked; `None` for a process
    /// or Docker resource.
    pub(crate) path: Option<&'a Path>,
    /// Reads the resource's identity now, in the row's encoding. `Ok(None)`
    /// means gone; `ErrorKind::PermissionDenied` is unreadable;
    /// `ErrorKind::NotFound` is an object whose identity marker is missing;
    /// `ErrorKind::TimedOut` is a tool past its bound; any other error is a
    /// crashed tool.
    pub(crate) read_identity: &'a dyn Fn() -> io::Result<Option<String>>,
}

/// Validate one attempt on current state.
pub(crate) fn validate(subject: &Subject<'_>) -> Outcome {
    let Some(recorded) = subject.row.canonical_file_identity.as_deref() else {
        return Outcome::Failed(owned::ERROR_VALIDATOR_IDENTITY_MISSING);
    };
    match (subject.read_identity)() {
        Ok(Some(current)) if current == recorded => {}
        Ok(_) => return Outcome::Protected(owned::PROTECTION_PATH_CHANGED),
        Err(error) => {
            return Outcome::Failed(match error.kind() {
                io::ErrorKind::PermissionDenied => owned::ERROR_VALIDATOR_UNREADABLE,
                io::ErrorKind::NotFound => owned::ERROR_VALIDATOR_IDENTITY_MISSING,
                io::ErrorKind::TimedOut => owned::ERROR_VALIDATOR_TOOL_TIMEOUT,
                _ => owned::ERROR_VALIDATOR_TOOL_CRASHED,
            })
        }
    }
    if let Some(path) = subject.path {
        let activity = ProcessActivity::capture();
        if activity.cwd_inside(path) {
            return Outcome::Protected(owned::PROTECTION_ACTIVE_PROCESS);
        }
        if activity.open_inside(path) {
            return Outcome::Protected(owned::PROTECTION_OPEN_FILE);
        }
    }
    Outcome::Proceed
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::sweep::GcState;

    fn row(identity: Option<&str>) -> LedgerRow {
        LedgerRow {
            id: "row".into(),
            kind: SweepKind::Worktree,
            resource_type: "git_worktree".into(),
            resource_identity: "1:2@/wt".into(),
            canonical_path: Some("/wt".into()),
            canonical_file_identity: identity.map(str::to_owned),
            state: GcState::Claimed,
            attempt_count: 0,
            next_attempt_at_ms: None,
            catalogue_class: String::new(),
            masked_path: "~/wt".into(),
            last_activity_at_ms: None,
            last_activity_evidence: String::new(),
            estimated: false,
            estimated_bytes: None,
            reclaimed_bytes: None,
            protection_reason: None,
            error_code: None,
            updated_at_ms: 0,
        }
    }

    fn decide(identity: Option<&str>, read: io::Result<Option<String>>) -> Outcome {
        let row = row(identity);
        let cell = std::cell::RefCell::new(Some(read));
        let read = || cell.borrow_mut().take().unwrap();
        validate(&Subject {
            kind: SweepKind::Worktree,
            row: &row,
            path: None,
            read_identity: &read,
        })
    }

    #[test]
    fn adr_008_every_unreadable_or_failed_read_fails_closed() {
        let err = |kind: io::ErrorKind| Err(io::Error::from(kind));
        for (read, code) in [
            (
                err(io::ErrorKind::PermissionDenied),
                owned::ERROR_VALIDATOR_UNREADABLE,
            ),
            (
                err(io::ErrorKind::NotFound),
                owned::ERROR_VALIDATOR_IDENTITY_MISSING,
            ),
            (
                Err(tool_error("GIT_TIMEOUT")),
                owned::ERROR_VALIDATOR_TOOL_TIMEOUT,
            ),
            (
                Err(tool_error("GIT_FAILED")),
                owned::ERROR_VALIDATOR_TOOL_CRASHED,
            ),
        ] {
            assert_eq!(decide(Some("1:2"), read), Outcome::Failed(code));
        }
        assert_eq!(
            decide(None, Ok(Some("1:2".into()))),
            Outcome::Failed(owned::ERROR_VALIDATOR_IDENTITY_MISSING)
        );
    }

    #[test]
    fn nfr_026_same_state_proceeds_every_time_and_a_changed_identity_cancels() {
        for _ in 0..3 {
            assert_eq!(
                decide(Some("1:2"), Ok(Some("1:2".into()))),
                Outcome::Proceed
            );
        }
        for read in [Ok(Some("1:3".to_owned())), Ok(None)] {
            assert_eq!(
                decide(Some("1:2"), read),
                Outcome::Protected(owned::PROTECTION_PATH_CHANGED)
            );
        }
    }
}
