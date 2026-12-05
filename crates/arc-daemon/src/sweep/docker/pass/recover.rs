//! The Docker-kind restart reconciliation of rows a crash left DELETING
//! (SRS 12.11). Verdicts are read from the engine before the ledger is
//! touched, so no engine call runs on the writer.
use super::super::{inventory, plan::Facts};
use super::delete::{current, delete, fail, Current};
use super::prune::prune;
use super::{gate_reason, now, Ctx};
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::{docker as wire, GcState, RunResult, SweepKind},
};
use arc_storage::{
    gc_ledger::{self as ledger, DeletingVerifier, Failure, LedgerRow, RecoveryVerdict},
    sweep_switch,
};
use std::{collections::HashMap, path::Path};

/// The Docker-kind restart verifier: verdicts are read from the engine
/// before the ledger is touched, so no engine call runs on the writer.
struct Verdicts(HashMap<String, RecoveryVerdict>);
impl DeletingVerifier for Verdicts {
    fn kind(&self) -> SweepKind {
        SweepKind::Docker
    }
    fn verify(&self, row: &LedgerRow) -> RecoveryVerdict {
        self.0
            .get(&row.id)
            .cloned()
            .unwrap_or(RecoveryVerdict::Resume)
    }
}

async fn verdict(executable: &Path, row: &LedgerRow) -> RecoveryVerdict {
    if row.resource_type == wire::RESOURCE_BUILD_CACHE {
        return RecoveryVerdict::Resume;
    }
    match current(executable, row, None).await {
        Ok(Current::Missing) => RecoveryVerdict::Deleted {
            reclaimed_bytes: row.estimated_bytes.unwrap_or(0),
        },
        Ok(Current::Present { fingerprint, .. })
            if row.canonical_file_identity.as_deref() == Some(fingerprint.as_str()) =>
        {
            RecoveryVerdict::Resume
        }
        Ok(Current::Present { .. }) => RecoveryVerdict::IdentityChanged,
        Err(_) => RecoveryVerdict::Failed("DOCKER_INSPECT_FAILED".into()),
    }
}

/// Reconcile the Docker rows a crash left DELETING.
pub(super) async fn recover(ctx: &Ctx<'_>, result: &mut RunResult) -> Result<(), &'static str> {
    let rows = ctx
        .store(|c| ledger::deleting_rows(c, SweepKind::Docker))
        .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut verdicts = HashMap::new();
    for row in &rows {
        verdicts.insert(row.id.clone(), verdict(ctx.executable, row).await);
    }
    let report = ctx
        .store(move |c| ledger::recover(c, &Verdicts(verdicts), now()))
        .await?;
    result.deleted += report.verified.len() as u64;
    result.protected += report.protected.len() as u64;
    result.failed += report.failed.len() as u64;
    if report.resume.is_empty() {
        return Ok(());
    }
    let facts = match inventory::containers(ctx.executable).await {
        Ok(fresh) => Facts::new(&fresh),
        Err(_) => return Ok(()),
    };
    for row in report.resume {
        debug_assert_eq!(row.state, GcState::Deleting);
        if row.resource_type == wire::RESOURCE_BUILD_CACHE {
            let gate = ctx
                .store(|c| {
                    crate::sweep::start_guard::load(c);
                    let gate = sweep_switch::gate(c)?;
                    Ok(if !sweep_switch::enabled(c, Key::SweeperDocker)? {
                        Some(wire::PROTECTION_SWITCH_OFF)
                    } else {
                        (!gate.allows_deletion()).then(|| gate_reason(gate))
                    })
                })
                .await?;
            match gate {
                Some(reason) => {
                    fail(ctx, &row.id, Failure::Protected(reason.into()), result).await?
                }
                None => prune(ctx, &row.id, result).await?,
            }
        } else {
            delete(ctx, &facts, row, true, result).await?;
        }
    }
    Ok(())
}
