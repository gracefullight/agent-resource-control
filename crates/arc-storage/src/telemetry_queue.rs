//! The daemon-only offline queue of anonymous usage events (SRS 17.5,
//! ADR-017): the bounded queue, the typed [`record`] entry point every
//! producer uses, and the persisted random install id.
//!
//! Safety rules fixed by the contract:
//! - the queue never holds more than [`MAX_QUEUED_EVENTS`] rows; an enqueue
//!   at the cap drops the oldest rows first, in the same transaction;
//! - turning `telemetry.enabled` OFF calls [`discard`] in the switch
//!   transaction (`crate::sweep_switch`), so no unsent row survives OFF;
//! - nothing here opens a socket: delivery is the daemon's, and only to an
//!   explicitly configured endpoint.
use crate::jobs::{JobError, JobResult};
use arc_ipc::{
    governor::{GovernorSwitchKey, GovernorSwitchState},
    sweep::telemetry::{InstallId, SwitchChanged, TelemetryEvent},
};
use rusqlite::{params, Connection};

/// The fixed row cap of the unsent queue.
pub const MAX_QUEUED_EVENTS: usize = 256;
/// The bound on one event's name and serialized properties.
pub const MAX_EVENT_NAME_BYTES: usize = 64;
pub const MAX_PROPS_BYTES: usize = 2048;

/// One queued event, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedEvent {
    pub id: i64,
    pub event_name: String,
    pub props_json: String,
    pub created_at_ms: u64,
}

/// Append one event, dropping the oldest rows so at most
/// [`MAX_QUEUED_EVENTS`] remain. Callers check `telemetry.enabled` first;
/// the event's property values are validated by Lane C's event types.
pub fn enqueue(
    connection: &Connection,
    event_name: &str,
    props_json: &str,
    now_ms: u64,
) -> JobResult<()> {
    if event_name.is_empty()
        || event_name.len() > MAX_EVENT_NAME_BYTES
        || props_json.len() > MAX_PROPS_BYTES
        || now_ms > arc_ipc::governor::MAX_SAFE_INTEGER
    {
        return Err(JobError::InvalidRequest);
    }
    connection.execute_batch("SAVEPOINT arc_telemetry_enqueue")?;
    let result = (|| {
        connection.execute(
            "INSERT INTO telemetry_queue(event_name,props_json,created_at) VALUES(?1,?2,?3)",
            params![event_name, props_json, now_ms as i64],
        )?;
        connection.execute(
            "DELETE FROM telemetry_queue WHERE id IN (SELECT id FROM telemetry_queue
             ORDER BY id DESC LIMIT -1 OFFSET ?1)",
            [MAX_QUEUED_EVENTS as i64],
        )?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            connection.execute_batch("RELEASE arc_telemetry_enqueue")?;
            Ok(())
        }
        Err(error) => {
            connection.execute_batch(
                "ROLLBACK TO arc_telemetry_enqueue; RELEASE arc_telemetry_enqueue",
            )?;
            Err(error)
        }
    }
}

/// The oldest `limit` events, for one delivery attempt.
pub fn oldest(connection: &Connection, limit: usize) -> JobResult<Vec<QueuedEvent>> {
    let mut statement = connection.prepare(
        "SELECT id,event_name,props_json,created_at FROM telemetry_queue ORDER BY id LIMIT ?1",
    )?;
    let rows = statement.query_map([limit.min(MAX_QUEUED_EVENTS) as i64], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get::<_, i64>(3)?))
    })?;
    rows.map(|row| {
        let (id, event_name, props_json, created) = row?;
        Ok(QueuedEvent {
            id,
            event_name,
            props_json,
            created_at_ms: u64::try_from(created).map_err(|_| JobError::StorageFailure)?,
        })
    })
    .collect()
}

/// Remove events a delivery confirmed.
pub fn remove(connection: &Connection, ids: &[i64]) -> JobResult<()> {
    for id in ids {
        connection.execute("DELETE FROM telemetry_queue WHERE id=?1", [id])?;
    }
    Ok(())
}

/// The number of unsent events.
pub fn len(connection: &Connection) -> JobResult<u64> {
    let count: i64 =
        connection.query_row("SELECT count(*) FROM telemetry_queue", [], |row| row.get(0))?;
    u64::try_from(count).map_err(|_| JobError::StorageFailure)
}

/// Drop every unsent event (`telemetry.enabled` OFF).
pub fn discard(connection: &Connection) -> JobResult<u64> {
    Ok(connection.execute("DELETE FROM telemetry_queue", [])? as u64)
}

/// Queue one typed event while `telemetry.enabled` is ON; `Ok(false)` when
/// it is OFF, so nothing is created after OFF. The only producer entry
/// point: properties come from [`TelemetryEvent`], never free text.
pub fn record(connection: &Connection, event: &TelemetryEvent, now_ms: u64) -> JobResult<bool> {
    if !crate::sweep_switch::enabled(connection, GovernorSwitchKey::TelemetryEnabled)? {
        return Ok(false);
    }
    let props = serde_json::to_string(&event.props()).map_err(|_| JobError::StorageFailure)?;
    enqueue(connection, event.name(), &props, now_ms)?;
    Ok(true)
}

/// The typed event of a queued row; `None` for a row outside the set,
/// which delivery drops unsent.
pub fn event_of(row: &QueuedEvent) -> Option<TelemetryEvent> {
    let props = serde_json::from_str(&row.props_json).ok()?;
    TelemetryEvent::decode(&row.event_name, &props)
}

/// The persisted random install id, created on first use. It survives
/// daemon restarts and is new in a fresh database (a reinstall).
pub fn install_id(connection: &Connection, now_ms: u64) -> JobResult<InstallId> {
    connection.execute(
        "INSERT OR IGNORE INTO telemetry_install(singleton,install_id,created_at)
         VALUES(1,lower(hex(randomblob(16))),?1)",
        [now_ms.min(arc_ipc::governor::MAX_SAFE_INTEGER) as i64],
    )?;
    let id: String = connection.query_row(
        "SELECT install_id FROM telemetry_install WHERE singleton=1",
        [],
        |row| row.get(0),
    )?;
    InstallId::parse(&id).ok_or(JobError::StorageFailure)
}

/// Called by `crate::policy::change_audit::switch` after every committed
/// switch change, inside its transaction: queues `switch_changed` while
/// telemetry is ON. Turning telemetry OFF records nothing (the switch
/// transaction then discards the queue). Best effort: a failed enqueue is
/// rolled back to its savepoint and never fails the switch change.
pub fn on_switch_changed(
    connection: &Connection,
    after: &GovernorSwitchState,
    now_ms: u64,
) -> JobResult<()> {
    if after.key == GovernorSwitchKey::TelemetryEnabled && !after.enabled {
        return Ok(());
    }
    let event = TelemetryEvent::SwitchChanged(SwitchChanged {
        key: after.key,
        enabled: after.enabled,
    });
    let _ = record(connection, &event, now_ms);
    Ok(())
}

#[cfg(test)]
#[path = "telemetry_queue/tests.rs"]
mod tests;
