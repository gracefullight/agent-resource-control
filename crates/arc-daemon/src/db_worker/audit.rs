//! Bounded independent audit writes on the existing SQLite worker.
use super::{jobs, DbClient};
use arc_storage::{audit::Event, jobs::JobError};
use std::time::Instant;

/// Use only for observations with no coupled state transaction. Callers that
/// already own a state transaction call `arc_storage::audit::append` there.
#[allow(dead_code)] // Reserved for the audit lanes.
pub(crate) async fn append(
    client: &DbClient,
    event: Event,
    deadline: Instant,
) -> Result<(), &'static str> {
    match jobs::call(client, jobs::Operation::Audit(event), deadline).await? {
        jobs::Value::Audit(result) => result.map_err(JobError::code),
        _ => Err(arc_ipc::ERROR_DB_BUSY),
    }
}

/// Why a maintenance append did not commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Deferred {
    /// The worker is stopping; nothing more will be written.
    Stopping,
    /// The row itself was refused; a retry cannot succeed.
    Invalid,
    /// The maintenance position was occupied, the deadline passed or the
    /// write failed. The row may be retried with the same id.
    Retry,
}

/// Append `event` once under `id` through the reserved maintenance position
/// (no client queue slot, no client `DbRejected`). A retry with the same id
/// after an attempt whose commit is unknown adds no second row.
pub(crate) async fn append_maintenance(
    client: &DbClient,
    id: &str,
    event: Event,
    deadline: Instant,
) -> Result<(), Deferred> {
    let ticket = client
        .admit_maintenance(deadline, jobs::Operation::AuditOnce(id.to_owned(), event))
        .map_err(|error| match error {
            super::DbError::Stopping | super::DbError::WorkerLost => Deferred::Stopping,
            _ => Deferred::Retry,
        })?;
    match ticket.receive_value().await {
        Ok(super::DbValue::Lifecycle(value)) => match *value {
            jobs::Value::Audit(Ok(())) => Ok(()),
            jobs::Value::Audit(Err(JobError::InvalidRequest)) => Err(Deferred::Invalid),
            _ => Err(Deferred::Retry),
        },
        Err(super::DbError::Stopping | super::DbError::WorkerLost) => Err(Deferred::Stopping),
        _ => Err(Deferred::Retry),
    }
}
