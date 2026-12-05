//! `notifications.critical_pressure` alert recorder (Phase 4 traffic-polish
//! Lane C). `resource_audit::start` feeds it every fresh Meter reading next
//! to the existing `resource.pressure` recorder.
//!
//! A transition of host memory or disk pressure to Critical becomes one
//! pending write; leaving Critical (or the first known non-Critical reading
//! after start, which closes an alert a previous run left open) becomes one
//! pending clear. Each write runs `arc_storage::pressure_alerts` in its own
//! transaction on the reserved maintenance position (never a client queue
//! slot, never an admission). The switch is read at the write: ON records
//! one alert and one `resource.pressure.alert` audit row, OFF records none.
//! A retried write reuses the transition time as its dedup key, so an
//! attempt whose commit was unknown adds no second alert. A failed write
//! backs off exponentially; the bounded backlog drops its oldest entry.
use super::DbClient;
use arc_core::meter::{DiskPressure, MemoryPressure};
use arc_ipc::meter::pressure_alerts::AlertResource;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const ATTEMPT_DEADLINE: Duration = Duration::from_secs(2);
const FIRST_BACKOFF: Duration = Duration::from_millis(50);
const MAX_BACKOFF: Duration = Duration::from_secs(2);
const MAX_PENDING: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    Critical(AlertResource, u64),
    Cleared(AlertResource, u64),
}

/// The last known Critical state per resource and the writes not yet done.
pub(crate) struct Recorder {
    critical: [(AlertResource, Option<bool>); 2],
    pending: VecDeque<Change>,
    backoff: Duration,
    retry_at: Option<Instant>,
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new()
    }
}

impl Recorder {
    pub(crate) fn new() -> Self {
        Self {
            critical: [(AlertResource::Memory, None), (AlertResource::Disk, None)],
            pending: VecDeque::new(),
            backoff: FIRST_BACKOFF,
            retry_at: None,
        }
    }

    /// One fresh reading of host pressure at `at_ms`; `None` is unknown and
    /// changes nothing.
    pub(crate) fn observe(
        &mut self,
        memory: Option<&MemoryPressure>,
        disk: Option<&DiskPressure>,
        at_ms: u64,
    ) {
        let memory = memory.map(|level| matches!(level, MemoryPressure::Critical));
        let disk = disk.map(|level| matches!(level, DiskPressure::Critical));
        self.update(AlertResource::Memory, memory, at_ms);
        self.update(AlertResource::Disk, disk, at_ms);
    }

    fn update(&mut self, resource: AlertResource, critical: Option<bool>, at_ms: u64) {
        let Some(critical) = critical else { return };
        let Some(slot) = self.critical.iter_mut().find(|(name, _)| *name == resource) else {
            return;
        };
        if slot.1 == Some(critical) {
            return;
        }
        slot.1 = Some(critical);
        if self.pending.len() == MAX_PENDING {
            if let Some(lost) = self.pending.pop_front() {
                eprintln!("ARC_PRESSURE_ALERT_DROPPED {lost:?}: pressure alert backlog full");
            }
        }
        self.pending.push_back(if critical {
            Change::Critical(resource, at_ms)
        } else {
            Change::Cleared(resource, at_ms)
        });
    }

    #[cfg(test)]
    pub(crate) fn pending(&self) -> Vec<Change> {
        self.pending.iter().copied().collect()
    }

    /// When the next write may be attempted, if one is waiting.
    pub(crate) fn next_attempt(&self, now: Instant) -> Option<Instant> {
        (!self.pending.is_empty()).then(|| self.retry_at.unwrap_or(now).max(now))
    }

    /// Write pending changes in order until one fails. Always `true`: the
    /// caller's own recorder reports a stopping worker.
    pub(crate) async fn flush(&mut self, client: &DbClient) -> bool {
        if self.retry_at.is_some_and(|at| Instant::now() < at) {
            return true;
        }
        while let Some(&change) = self.pending.front() {
            let deadline = Instant::now() + ATTEMPT_DEADLINE;
            let result = super::jobs::sweep(client, deadline, true, move |connection| {
                apply(connection, change)
            })
            .await;
            match result {
                Ok(Ok(())) => {
                    self.pending.pop_front();
                    self.backoff = FIRST_BACKOFF;
                    self.retry_at = None;
                }
                Ok(Err(arc_storage::jobs::JobError::InvalidRequest)) => {
                    eprintln!("ARC_PRESSURE_ALERT_DROPPED {change:?}: refused");
                    self.pending.pop_front();
                }
                _ => {
                    self.retry_at = Some(Instant::now() + self.backoff);
                    self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
                    return true;
                }
            }
        }
        true
    }
}

/// One change in its own transaction.
pub(crate) fn apply(
    connection: &mut rusqlite::Connection,
    change: Change,
) -> Result<(), arc_storage::jobs::JobError> {
    use arc_storage::pressure_alerts::{clear, record_critical};
    let tx = connection.transaction()?;
    match change {
        Change::Critical(resource, at) => {
            record_critical(&tx, resource, at, super::jobs::now())?;
        }
        Change::Cleared(resource, at) => {
            clear(&tx, resource, at)?;
        }
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
#[path = "pressure_alert_tests.rs"]
mod tests;
