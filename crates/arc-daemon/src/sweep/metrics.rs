//! `sweep.metrics` (headless-Sweeper contract; the metrics lane owns it).
//!
//! `gc.process.terminated` is read from persisted, confirmed Reaper
//! outcomes on the existing single writer
//! (`arc_storage::reaper::confirmed_terminations`). A saturated writer stays
//! `DB_BUSY`; any other failed read is `SWEEP_UNAVAILABLE`, never zero.
//!
//! Owned-resources contract: the Worktree and browser metrics are computed
//! in the same writer read by their lanes' functions
//! (`worktree::footprint_bytes`/`removed`, `browser::footprint_bytes`/`removed`).
//!
//! Conversation-cache contract: `gc.conversation.removed` is Lane A's
//! `conversation::removed`; `gc.skipped.protected` and
//! `gc.reclaimed.allocated_bytes` are read from the single recording point
//! `arc_storage::gc_ledger::outcomes` (Lane C).
use super::db;
use crate::db_worker::DbClient;
use arc_ipc::sweep::{metrics::MetricsResult, ERROR_UNAVAILABLE};
use arc_storage::{gc_ledger::outcomes, jobs::JobError};
use std::time::Instant;

pub(crate) async fn read(
    client: &DbClient,
    deadline: Instant,
) -> Result<MetricsResult, &'static str> {
    db(client, deadline, |connection| {
        Ok(MetricsResult {
            process_terminated: arc_storage::reaper::confirmed_terminations(connection)?,
            worktree_footprint_bytes: super::worktree::footprint_bytes(connection)?,
            worktree_removed: super::worktree::removed(connection)?,
            browser_footprint_bytes: super::browser::footprint_bytes(connection)?,
            browser_removed: super::browser::removed(connection)?,
            conversation_removed: super::conversation::removed(connection)?,
            skipped_protected: outcomes::skipped_protected_count(connection)?,
            reclaimed_allocated_bytes: outcomes::reclaimed_allocated_bytes(connection)?,
        })
    })
    .await?
    .map_err(failure)
}

fn failure(error: JobError) -> &'static str {
    match error {
        JobError::Busy => error.code(),
        _ => ERROR_UNAVAILABLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_busy_writer_is_retryable_and_no_failure_reads_as_zero() {
        assert_eq!(failure(JobError::Busy), "DB_BUSY");
        for error in [JobError::StorageFailure, JobError::InvalidRequest] {
            assert_eq!(failure(error), ERROR_UNAVAILABLE);
        }
    }
}
