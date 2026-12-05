//! The `process` kind's restart verifier (SRS 12.11): every ledger row left
//! DELETING by an earlier daemon gets a verdict from fresh native evidence
//! before any new pass of this kind.
//!
//! - A launch descendant whose recorded process ended was terminated:
//!   VERIFIED with its recorded amount. A PID that now names another
//!   process or executable is `IdentityChanged` and never signalled. The
//!   same live process stays DELETING and the next pass continues it
//!   (re-verified, force-killed only after the grace).
//! - A managed-exec child can be signalled only through its wrapper's
//!   capability, which does not survive a restart: an ended child is
//!   VERIFIED, a live one FAILED `TERMINATION_UNCONFIRMED`, never signalled.
use super::{
    native::{self, Identity, Recorded},
    store::{self, LAUNCH_PROCESS},
    Ctx, KIND,
};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_ipc::jobs::JobId;
use arc_storage::{
    gc_ledger::{self as ledger, DeletingVerifier, LedgerRow, RecoveryVerdict},
    jobs::JobResult,
    reaper::RESOURCE_TYPE as MANAGED_PROCESS,
};
use rusqlite::Connection;
use std::collections::HashMap;

/// The verdicts computed outside the writer, applied by `gc_ledger::recover`.
struct Verdicts(HashMap<String, RecoveryVerdict>);

impl DeletingVerifier for Verdicts {
    fn kind(&self) -> arc_ipc::sweep::SweepKind {
        KIND
    }
    fn verify(&self, row: &LedgerRow) -> RecoveryVerdict {
        self.0
            .get(&row.id)
            .cloned()
            .unwrap_or_else(|| RecoveryVerdict::Failed("IDENTITY_INDETERMINATE".into()))
    }
}

/// `pid:start_token:boot_id` of a launch descendant.
pub(super) fn parse_identity(key: &str) -> Option<ProcessIdentity> {
    let mut parts = key.splitn(3, ':');
    let identity = ProcessIdentity {
        pid: parts.next()?.parse().ok()?,
        start_token: parts.next()?.to_owned(),
        boot_id: parts.next()?.to_owned(),
    };
    identity.is_valid().then_some(identity)
}

/// The DELETING rows with the managed child of each `MANAGED_PROCESS` row.
type Pending = Vec<(LedgerRow, Option<ProcessIdentity>, bool)>;

fn pending(c: &mut Connection) -> JobResult<Pending> {
    let mut rows = Vec::new();
    for row in ledger::deleting_rows(c, KIND)? {
        let (child, finished) = match JobId::try_from(row.resource_identity.clone()) {
            Ok(job) if row.resource_type == MANAGED_PROCESS => {
                match arc_storage::jobs::get(c, &job)? {
                    Some(job) => (job.child, job.outcome.is_some()),
                    None => (None, true),
                }
            }
            _ => (None, false),
        };
        rows.push((row, child, finished));
    }
    Ok(rows)
}

fn verdict(row: &LedgerRow, child: Option<&ProcessIdentity>, finished: bool) -> RecoveryVerdict {
    let reclaimed_bytes = row.estimated_bytes.unwrap_or(0);
    if row.resource_type == MANAGED_PROCESS {
        let ended = finished
            || child.is_none_or(|child| {
                matches!(
                    probe_live(child),
                    IdentityStatus::Missing | IdentityStatus::Mismatch
                )
            });
        return if ended {
            RecoveryVerdict::Deleted { reclaimed_bytes }
        } else {
            RecoveryVerdict::Failed("TERMINATION_UNCONFIRMED".into())
        };
    }
    if row.resource_type != LAUNCH_PROCESS {
        return RecoveryVerdict::Failed("UNKNOWN_RESOURCE".into());
    }
    let Some(process) = parse_identity(&row.resource_identity) else {
        return RecoveryVerdict::Failed("UNKNOWN_RESOURCE".into());
    };
    // SAFETY: getuid has no preconditions and cannot fail.
    let record = Recorded {
        process,
        uid: unsafe { libc::getuid() },
        executable: row.canonical_path.clone(),
        file_identity: row.canonical_file_identity.clone(),
    };
    match native::identity(&record) {
        Identity::Gone => RecoveryVerdict::Deleted { reclaimed_bytes },
        Identity::Changed => RecoveryVerdict::IdentityChanged,
        Identity::Matches => RecoveryVerdict::Resume,
        Identity::Indeterminate => RecoveryVerdict::Failed("IDENTITY_INDETERMINATE".into()),
    }
}

/// Run the verifier once; the caller records that it ran.
pub(super) async fn recover(ctx: &Ctx<'_>) -> Result<(), &'static str> {
    let rows = ctx.store(pending).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let verdicts = Verdicts(
        rows.iter()
            .map(|(row, child, finished)| (row.id.clone(), verdict(row, child.as_ref(), *finished)))
            .collect(),
    );
    let now = ctx.now;
    ctx.store(move |c| {
        let report = ledger::recover(c, &verdicts, now)?;
        for id in &report.verified {
            if let Some(row) = ledger::get(c, id)? {
                let resource: Option<String> = c
                    .query_row(
                        "SELECT id FROM resource_objects WHERE resource_type=?1 AND resource_identity=?2",
                        [&row.resource_type, &row.resource_identity],
                        |r| r.get(0),
                    )
                    .ok();
                if let Some(resource) = resource {
                    store::settle(c, &resource, "RECLAIMED")?;
                }
            }
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::sweep::GcState;

    fn row(resource_type: &str, identity: &str) -> LedgerRow {
        LedgerRow {
            id: "a".into(),
            kind: KIND,
            resource_type: resource_type.into(),
            resource_identity: identity.into(),
            canonical_path: Some("/bin/sleep".into()),
            canonical_file_identity: Some("1:2".into()),
            state: GcState::Deleting,
            attempt_count: 0,
            next_attempt_at_ms: None,
            catalogue_class: "orphan_process".into(),
            masked_path: "sleep · pid 1".into(),
            last_activity_at_ms: None,
            last_activity_evidence: String::new(),
            estimated: true,
            estimated_bytes: Some(7),
            reclaimed_bytes: None,
            protection_reason: None,
            error_code: None,
            updated_at_ms: 0,
        }
    }

    #[test]
    fn a_restart_never_resumes_what_it_cannot_identify() {
        let me = ProcessIdentity::capture(std::process::id()).unwrap();
        let key = format!("{}:{}:{}", me.pid, me.start_token, me.boot_id);
        assert_eq!(parse_identity(&key), Some(me.clone()));
        assert_eq!(parse_identity("1:x:y"), None);
        // This test process runs another executable than the record names.
        assert_eq!(
            verdict(&row(LAUNCH_PROCESS, &key), None, false),
            RecoveryVerdict::IdentityChanged
        );
        let mut gone = me.clone();
        gone.start_token = "1".into();
        let gone = format!("{}:{}:{}", gone.pid, gone.start_token, gone.boot_id);
        assert!(matches!(
            verdict(&row(LAUNCH_PROCESS, &gone), None, false),
            RecoveryVerdict::IdentityChanged | RecoveryVerdict::Deleted { .. }
        ));
        // A managed child cannot be signalled after a restart.
        assert_eq!(
            verdict(&row(MANAGED_PROCESS, "x"), Some(&me), false),
            RecoveryVerdict::Failed("TERMINATION_UNCONFIRMED".into())
        );
        assert_eq!(
            verdict(&row(MANAGED_PROCESS, "x"), Some(&me), true),
            RecoveryVerdict::Deleted { reclaimed_bytes: 7 }
        );
    }
}
