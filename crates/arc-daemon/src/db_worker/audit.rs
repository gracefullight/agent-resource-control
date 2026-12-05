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

/// NFR-027 item 2: one `ipc.connection.closed` audit row (payload reason
/// `stalled_connection_closed`) per reply write that reached its write
/// limit, after `connection::stalled::closed` counted it in
/// `write_timeouts` and the connection was closed. The connection path
/// only counts; this auditor runs on the resource-audit task and appends
/// through the reserved maintenance position, so a stalled client never
/// waits on, or occupies, the database writer. No peer identity is kept.
pub(crate) struct StalledAuditor {
    seen: u64,
    nonce: String,
    backoff: std::time::Duration,
    retry_at: Option<Instant>,
}

const STALLED_FIRST_BACKOFF: std::time::Duration = std::time::Duration::from_millis(50);
const STALLED_MAX_BACKOFF: std::time::Duration = std::time::Duration::from_secs(2);

impl StalledAuditor {
    /// Counts closes from the daemon's start (the counter starts at zero).
    pub(crate) fn new() -> Self {
        let nonce = arc_core::process_identity::random_job_id()
            .unwrap_or_else(|_| format!("{:x}", std::process::id()));
        Self {
            seen: 0,
            nonce,
            backoff: STALLED_FIRST_BACKOFF,
            retry_at: None,
        }
    }

    fn total(client: &DbClient) -> u64 {
        client.metrics.snapshot().counters[crate::runtime_metrics::Counter::WriteTimeouts as usize]
    }

    /// When the next append may be attempted, if a close is unaudited.
    pub(crate) fn next_attempt(&self, client: &DbClient, now: Instant) -> Option<Instant> {
        (Self::total(client) > self.seen).then(|| self.retry_at.unwrap_or(now).max(now))
    }

    /// Append one row per close not yet audited. `false` once stopping.
    pub(crate) async fn flush(&mut self, client: &DbClient) -> bool {
        if self.retry_at.is_some_and(|at| Instant::now() < at) {
            return true;
        }
        let total = Self::total(client);
        while self.seen < total {
            let sequence = self.seen + 1;
            let event = Event {
                class: arc_storage::audit::Class::ConnectionClosed,
                severity: arc_storage::audit::Severity::Warn,
                entity_id: Some("ipc".into()),
                payload_redacted: Some(serde_json::json!({
                    "reason": arc_policy::traffic_gate::GateReason::StalledConnectionClosed.as_str(),
                    "limit": "write_timeout",
                    "write_timeouts": sequence,
                })),
                created_at_ms: jobs::now(),
            };
            let id = format!("sc-{}-{sequence}", self.nonce);
            let deadline = Instant::now() + std::time::Duration::from_secs(2);
            match append_maintenance(client, &id, event, deadline).await {
                Ok(()) | Err(Deferred::Invalid) => {
                    self.seen = sequence;
                    self.backoff = STALLED_FIRST_BACKOFF;
                    self.retry_at = None;
                }
                Err(Deferred::Retry) => {
                    self.retry_at = Some(Instant::now() + self.backoff);
                    self.backoff = (self.backoff * 2).min(STALLED_MAX_BACKOFF);
                    return true;
                }
                Err(Deferred::Stopping) => return false,
            }
        }
        true
    }
}
