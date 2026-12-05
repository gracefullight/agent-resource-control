//! `sweep.birth`: record one managed birth reported by the wrapper that ran
//! the job (owned-resources contract, wave 1; SRS 12.4). Contract-owned.
//!
//! A report is accepted only when the connection's peer is the report's
//! `observer`, that very process (PID, start time, boot) is alive, and the
//! job's `job_lifecycle` row names it as its wrapper; anything else is
//! `INVALID_REQUEST` and nothing is written. The accepted birth is joined to
//! `resource_objects`, `resource_leases` and `resource_births` in one writer
//! transaction (`arc_storage::births::record`). Lanes read births with
//! `arc_storage::births::for_resource`; they never write this route.
use super::db;
use crate::db_worker::DbClient;
use arc_core::process_identity::{probe_live, IdentityStatus};
use arc_ipc::{
    sweep::birth::{BirthReport, BirthResult},
    ERROR_INVALID_REQUEST,
};
use arc_storage::{births, jobs::JobError};
use std::time::Instant;

pub(crate) async fn ingest(
    client: &DbClient,
    report: BirthReport,
    peer: u32,
    deadline: Instant,
) -> Result<BirthResult, &'static str> {
    if report.observer.pid != peer || probe_live(&report.observer) != IdentityStatus::VerifiedMatch
    {
        return Err(ERROR_INVALID_REQUEST);
    }
    let now = crate::db_worker::jobs::now();
    let resource_id = db(client, deadline, move |c| {
        if !births::job_observed_by(c, report.job_id.as_str(), &report.observer)? {
            return Err(JobError::InvalidRequest);
        }
        births::record(c, &report, now)
    })
    .await?
    .map_err(JobError::code)?;
    Ok(BirthResult { resource_id })
}
