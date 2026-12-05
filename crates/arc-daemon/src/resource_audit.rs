//! Resource lane owns the pressure observer started by the supervisor.
//!
//! Each elevated level the Meter publishes becomes one `resource.pressure`
//! row. The row is appended through the database worker's reserved
//! maintenance position, the one retention uses (`DbClient::
//! admit_maintenance`): it never takes a client queue slot and a refusal is
//! never a client `DbRejected`. A transition is recorded in [`Recorder`] the
//! moment it is observed and kept until it commits, even after the level has
//! returned to Normal. An occupied position or a failed attempt backs off
//! exponentially instead of spinning; a retry reuses the row's stable id, so
//! an attempt whose commit was unknown adds no second row. A row is dropped
//! only when the worker refuses it as invalid or the bounded backlog
//! overflows, and each drop is reported on the daemon log.
use crate::db_worker::{
    audit::{self, Deferred},
    DbClient,
};
use arc_core::meter::{DiskPressure, MemoryPressure};
use arc_meter::SnapshotReader;
use arc_storage::audit::{Class, Event, Severity};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const CADENCE: Duration = Duration::from_millis(250);
const ATTEMPT_DEADLINE: Duration = Duration::from_secs(2);
const FIRST_BACKOFF: Duration = Duration::from_millis(50);
const MAX_BACKOFF: Duration = Duration::from_secs(2);
/// Transitions are rare; a backlog this long means the writer is gone.
const MAX_PENDING: usize = 256;

#[derive(Clone, Copy)]
pub(crate) enum Observation {
    Unknown,
    Normal,
    Elevated(&'static str),
}

struct Pending {
    id: String,
    resource: &'static str,
    level: &'static str,
    at: u64,
}

/// The last audited level per resource and the rows not yet committed.
pub(crate) struct Recorder {
    previous: [(&'static str, Option<&'static str>); 2],
    pending: VecDeque<Pending>,
    backoff: Duration,
    retry_at: Option<Instant>,
    sequence: u64,
    nonce: String,
}

impl Recorder {
    pub(crate) fn new() -> Self {
        let nonce = arc_core::process_identity::random_job_id()
            .unwrap_or_else(|_| format!("{:x}", std::process::id()));
        Self {
            previous: [("memory", None), ("disk", None)],
            pending: VecDeque::new(),
            backoff: FIRST_BACKOFF,
            retry_at: None,
            sequence: 0,
            nonce,
        }
    }

    /// Record one reading; an elevated level that differs from the last
    /// recorded one is kept as a pending row.
    pub(crate) fn observe(&mut self, resource: &'static str, observation: Observation, at: u64) {
        let Some(slot) = self.previous.iter_mut().find(|(name, _)| *name == resource) else {
            return;
        };
        match observation {
            Observation::Unknown => {}
            Observation::Normal => slot.1 = None,
            Observation::Elevated(level) if slot.1 != Some(level) => {
                slot.1 = Some(level);
                self.sequence += 1;
                if self.pending.len() == MAX_PENDING {
                    if let Some(lost) = self.pending.pop_front() {
                        eprintln!(
                            "ARC_RESOURCE_AUDIT_DROPPED resource={} level={} at_ms={}: pressure audit backlog full",
                            lost.resource, lost.level, lost.at
                        );
                    }
                }
                self.pending.push_back(Pending {
                    id: format!("rp-{}-{}", self.nonce, self.sequence),
                    resource,
                    level,
                    at,
                });
            }
            Observation::Elevated(_) => {}
        }
    }

    /// Rows still waiting to commit.
    #[cfg(test)]
    pub(crate) fn pending(&self) -> usize {
        self.pending.len()
    }

    /// When the next append may be attempted, if one is waiting.
    pub(crate) fn next_attempt(&self, now: Instant) -> Option<Instant> {
        (!self.pending.is_empty()).then(|| self.retry_at.unwrap_or(now).max(now))
    }

    /// Append pending rows in order until one is deferred. Returns false
    /// once the worker is stopping.
    pub(crate) async fn flush(&mut self, client: &DbClient) -> bool {
        if self.retry_at.is_some_and(|at| Instant::now() < at) {
            return true;
        }
        while let Some(head) = self.pending.front() {
            let event = Event {
                class: Class::ResourcePressure,
                severity: Severity::Warn,
                entity_id: Some(head.resource.into()),
                payload_redacted: Some(serde_json::json!({
                    "resource": head.resource, "level": head.level, "source": "meter"
                })),
                created_at_ms: head.at,
            };
            match audit::append_maintenance(
                client,
                &head.id,
                event,
                Instant::now() + ATTEMPT_DEADLINE,
            )
            .await
            {
                Ok(()) => {
                    self.pending.pop_front();
                    self.backoff = FIRST_BACKOFF;
                    self.retry_at = None;
                }
                Err(Deferred::Invalid) => {
                    eprintln!(
                        "ARC_RESOURCE_AUDIT_DROPPED resource={} level={} at_ms={}: row refused",
                        head.resource, head.level, head.at
                    );
                    self.pending.pop_front();
                }
                Err(Deferred::Retry) => {
                    self.retry_at = Some(Instant::now() + self.backoff);
                    self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
                    return true;
                }
                Err(Deferred::Stopping) => return false,
            }
        }
        true
    }
}

fn memory(value: Option<&MemoryPressure>) -> Observation {
    match value {
        Some(MemoryPressure::Normal) => Observation::Normal,
        Some(MemoryPressure::Warning) => Observation::Elevated("warning"),
        Some(MemoryPressure::Critical) => Observation::Elevated("critical"),
        None => Observation::Unknown,
    }
}

fn disk(value: Option<&DiskPressure>) -> Observation {
    match value {
        Some(DiskPressure::Normal) => Observation::Normal,
        Some(DiskPressure::Warning) => Observation::Elevated("warning"),
        Some(DiskPressure::Critical) => Observation::Elevated("critical"),
        None => Observation::Unknown,
    }
}

/// The pressure observer (with a Meter) and the stalled-connection audit
/// (NFR-027, always): one task, one cadence.
pub(super) fn start(
    client: &DbClient,
    reader: Option<SnapshotReader>,
) -> Option<tokio::task::JoinHandle<()>> {
    let client = client.clone();
    Some(tokio::spawn(async move {
        let mut recorder = Recorder::new();
        let mut alerts = crate::db_worker::pressure_alert::Recorder::new();
        let mut stalled = audit::StalledAuditor::new();
        loop {
            if let Some(snapshot) = reader.as_ref().and_then(SnapshotReader::snapshot) {
                if snapshot.age_ms <= snapshot.cadence.stale_after_ms {
                    if let Some(at) = snapshot.sampled_at_ms {
                        let host = &snapshot.host;
                        recorder.observe(
                            "memory",
                            memory(host.memory_pressure.reading.value()),
                            at,
                        );
                        alerts.observe(
                            host.memory_pressure.reading.value(),
                            host.filesystem.pressure.reading.value(),
                            at,
                        );
                        recorder.observe(
                            "disk",
                            disk(host.filesystem.pressure.reading.value()),
                            at,
                        );
                    }
                }
            }
            if !recorder.flush(&client).await {
                return;
            }
            if !alerts.flush(&client).await || !stalled.flush(&client).await {
                return;
            }
            // Wake for the next reading, or earlier for a due retry.
            let now = Instant::now();
            let wake = [
                recorder.next_attempt(now),
                alerts.next_attempt(now),
                stalled.next_attempt(&client, now),
            ]
            .into_iter()
            .flatten()
            .fold(now + CADENCE, Instant::min);
            tokio::time::sleep_until(tokio::time::Instant::from_std(
                wake.max(now + Duration::from_millis(1)),
            ))
            .await;
        }
    }))
}

#[cfg(test)]
#[path = "db_worker/resource_audit_tests.rs"]
mod tests;
