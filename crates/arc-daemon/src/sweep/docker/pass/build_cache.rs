//! The BuildKit cache: one ledger resource, pruned with the `until` filter
//! (SRS 12.15). Never `system prune`.
//!
//! Headless-Sweeper contract: this file holds the cache's discovery and
//! recording (headless lane); the claim-to-prune steps live in
//! [`super::prune`] (global-OFF lane).
use super::super::store;
use super::{
    now,
    prune::{claim, prune},
    Ctx,
};
use arc_ipc::sweep::{docker as wire, RunResult, SweepKind};
use arc_storage::{
    gc_ledger::{self as ledger, Candidate, Discovery, LedgerRow},
    jobs::JobResult,
};
use rusqlite::Connection;

const BUILD_CACHE_IDENTITY: &str = "buildkit";

/// Discover the BuildKit cache in the pass's recording transaction: the
/// ELIGIBLE row, or `None` when another pass holds it or it backs off.
pub(super) fn record(c: &Connection, at: u64) -> JobResult<Option<LedgerRow>> {
    let found = ledger::discover(
        c,
        &Candidate {
            kind: SweepKind::Docker,
            resource_type: wire::RESOURCE_BUILD_CACHE.into(),
            resource_identity: BUILD_CACHE_IDENTITY.into(),
            canonical_path: Some(BUILD_CACHE_IDENTITY.into()),
            canonical_file_identity: None,
            ownership_level: store::OWNERSHIP_LEVEL.into(),
            ownership_evidence: "sweeper.docker on a local engine".into(),
            gc_reason: format!("BuildKit cache unused {} days", wire::BUILD_CACHE_DAYS),
            catalogue_class: wire::CLASS_BUILD_CACHE.into(),
            masked_path: "build cache".into(),
            last_activity_at_ms: None,
            last_activity_evidence: wire::EVIDENCE_BUILD_CACHE.into(),
            estimated: false,
            estimated_bytes: None,
        },
        at,
    )?;
    let row = match found {
        Discovery::Found(row) | Discovery::Refreshed(row) => row,
        _ => return Ok(None),
    };
    if !ledger::eligible(c, &row.id, at)? {
        return Ok(None);
    }
    ledger::get(c, &row.id)
}

/// Claim and prune the recorded cache row after the pass's other deletes.
pub(super) async fn build_cache(
    ctx: &Ctx<'_>,
    recorded: Option<String>,
    result: &mut RunResult,
) -> Result<(), &'static str> {
    result.candidates += 1;
    let Some(id) = recorded else {
        return Ok(());
    };
    let claimed = ctx.store(move |c| claim(c, &id, now())).await?;
    match claimed {
        (Some(id), _) => prune(ctx, &id, result).await,
        (None, scan_only) => {
            result.scan_only |= scan_only;
            Ok(())
        }
    }
}
