//! `notifications.critical_pressure` (SRS 15.5 L2154; Phase 4
//! traffic-polish contract). [`read`] serves the stored alerts behind
//! `meter.pressure_alerts`. [`record_critical`] writes one `pressure_alerts`
//! row and one `resource.pressure.alert` audit row (payload reason
//! `pressure_alert`) per transition to Critical while the switch is ON at
//! the write, and nothing while it is OFF. A transition is deduplicated by
//! its `dedup_key` (a retry of one observation) and by an alert of the same
//! resource that has not cleared yet (a repeated observation, or a daemon
//! restart during one Critical period). [`clear`] closes the open alert.
use crate::{
    audit::{self, Class, Event, Severity},
    jobs::{JobError, JobResult},
};
use arc_ipc::{
    governor::GovernorSwitchKey,
    meter::pressure_alerts::{
        AlertLevel, AlertResource, PressureAlert, PressureAlerts, MAX_ALERTS, SCHEMA_VERSION,
    },
};
use rusqlite::Connection;

/// The switch and the newest [`MAX_ALERTS`] alerts, in the caller's transaction.
pub fn read(connection: &Connection) -> JobResult<PressureAlerts> {
    let enabled =
        crate::learning::state(connection, GovernorSwitchKey::CriticalPressureAlerts)?.enabled;
    let mut statement = connection.prepare(
        "SELECT id,resource,level,transition_at_ms,cleared_at_ms FROM pressure_alerts
         ORDER BY transition_at_ms DESC, id DESC LIMIT ?1",
    )?;
    let rows = statement.query_map([MAX_ALERTS as i64], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, Option<i64>>(4)?,
        ))
    })?;
    let mut alerts = Vec::new();
    for row in rows {
        let (id, resource, level, at, cleared) = row?;
        let unsigned = |v: i64| u64::try_from(v).map_err(|_| JobError::StorageFailure);
        let alert = PressureAlert {
            id: unsigned(id)?,
            resource: match resource.as_str() {
                "memory" => AlertResource::Memory,
                "disk" => AlertResource::Disk,
                _ => return Err(JobError::StorageFailure),
            },
            level: match level.as_str() {
                "critical" => AlertLevel::Critical,
                _ => return Err(JobError::StorageFailure),
            },
            transition_at_ms: unsigned(at)?,
            cleared_at_ms: cleared.map(unsigned).transpose()?,
        };
        alerts.push(alert);
    }
    let reply = PressureAlerts {
        schema_version: SCHEMA_VERSION,
        enabled,
        alerts,
    };
    reply
        .is_valid()
        .then_some(reply)
        .ok_or(JobError::StorageFailure)
}

/// The outcome of one observed transition to Critical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// A new alert row and its audit row, with the alert id.
    Alerted(u64),
    /// The transition was already recorded or an alert is still open.
    Duplicate,
    /// `notifications.critical_pressure` is OFF: nothing is recorded.
    Disabled,
}

const fn resource_name(resource: AlertResource) -> &'static str {
    match resource {
        AlertResource::Memory => "memory",
        AlertResource::Disk => "disk",
    }
}

/// Record a transition of `resource` to Critical observed at `at_ms`. Call
/// inside a transaction: the alert and its audit row commit together.
pub fn record_critical(
    connection: &Connection,
    resource: AlertResource,
    at_ms: u64,
    now_ms: u64,
) -> JobResult<Recorded> {
    if at_ms > arc_ipc::jobs::MAX_TIMESTAMP || now_ms > arc_ipc::jobs::MAX_TIMESTAMP {
        return Err(JobError::InvalidRequest);
    }
    let key = GovernorSwitchKey::CriticalPressureAlerts;
    if !crate::learning::state(connection, key)?.enabled {
        return Ok(Recorded::Disabled);
    }
    let name = resource_name(resource);
    let open: i64 = connection.query_row(
        "SELECT count(*) FROM pressure_alerts WHERE resource=?1 AND cleared_at_ms IS NULL",
        [name],
        |row| row.get(0),
    )?;
    if open > 0 {
        return Ok(Recorded::Duplicate);
    }
    let dedup_key = format!("{name}-critical-{at_ms}");
    let inserted = connection.execute(
        "INSERT INTO pressure_alerts(resource,level,transition_at_ms,dedup_key,recorded_at_ms)
         VALUES(?1,'critical',?2,?3,?4) ON CONFLICT(dedup_key) DO NOTHING",
        rusqlite::params![name, at_ms as i64, dedup_key, now_ms as i64],
    )?;
    if inserted == 0 {
        return Ok(Recorded::Duplicate);
    }
    let id = u64::try_from(connection.last_insert_rowid()).map_err(|_| JobError::StorageFailure)?;
    audit::append(
        connection,
        &Event {
            class: Class::PressureAlert,
            severity: Severity::Warn,
            entity_id: Some(name.into()),
            payload_redacted: Some(serde_json::json!({
                "reason": arc_policy::traffic_gate::GateReason::PressureAlert.as_str(),
                "resource": name,
                "level": "critical",
                "alert_id": id,
            })),
            created_at_ms: at_ms,
        },
    )?;
    Ok(Recorded::Alerted(id))
}

/// Close the open alert of `resource`: pressure left Critical at `at_ms`
/// (never before the transition). Returns the number of alerts closed.
pub fn clear(connection: &Connection, resource: AlertResource, at_ms: u64) -> JobResult<usize> {
    if at_ms > arc_ipc::jobs::MAX_TIMESTAMP {
        return Err(JobError::InvalidRequest);
    }
    Ok(connection.execute(
        "UPDATE pressure_alerts SET cleared_at_ms=max(?2,transition_at_ms)
         WHERE resource=?1 AND cleared_at_ms IS NULL",
        rusqlite::params![resource_name(resource), at_ms as i64],
    )?)
}

#[cfg(test)]
#[path = "pressure_alerts/record_tests.rs"]
mod record_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gc_ledger::tests::TempDb;
    use arc_ipc::governor::{GovernorMutationResult, SetGovernorSwitchRequest};

    const KEY: GovernorSwitchKey = GovernorSwitchKey::CriticalPressureAlerts;

    fn set(connection: &mut Connection, enabled: bool, revision: u64) -> GovernorMutationResult {
        let request = SetGovernorSwitchRequest {
            key: KEY,
            enabled,
            expected_revision: revision,
            mutation_id: format!("{revision}-{}", "d".repeat(32)),
        };
        let tx = connection.transaction().unwrap();
        let result = crate::governor::set_switch(&tx, &request, 70).unwrap();
        tx.commit().unwrap();
        result
    }

    /// Wave-1 seam: a fresh schema-20 database reads the switch default
    /// (ON) and an empty, valid list (no transition has been observed).
    #[test]
    fn a_fresh_database_reads_the_default_switch_and_no_alert() {
        let mut db = TempDb::new("pressure-alerts-read");
        let read = read(db.connection()).unwrap();
        assert_eq!(read.schema_version, SCHEMA_VERSION);
        assert!(read.enabled);
        assert!(read.alerts.is_empty());
    }

    /// SRS 15.5 L2154 item 1: default ON at revision 0 on the existing
    /// switch route; a compare-and-set with one `policy.changed` row per
    /// change and none for a no-op or a stale revision. It is neither a
    /// sweep nor a learning key, and the read reports the committed value.
    #[test]
    fn critical_pressure_switch_defaults_on_and_is_a_compare_and_set_with_one_row_per_change() {
        let mut db = TempDb::new("pressure-alerts-switch");
        let connection = db.connection();
        assert!(KEY.is_phase4() && !KEY.is_learning() && !KEY.is_sweep());
        assert_eq!(KEY.as_str(), "notifications.critical_pressure");
        assert_eq!(GovernorSwitchKey::NOTIFICATIONS, [KEY]);
        let initial = crate::learning::state(connection, KEY).unwrap();
        assert_eq!(
            (initial.enabled, initial.revision, initial.updated_at_ms),
            (true, 0, None)
        );
        assert!(matches!(
            set(connection, false, 0),
            GovernorMutationResult::Committed { changed: true, .. }
        ));
        assert!(matches!(
            set(connection, true, 0),
            GovernorMutationResult::Conflict { .. }
        ));
        assert!(matches!(
            set(connection, false, 1),
            GovernorMutationResult::Committed { changed: false, .. }
        ));
        assert!(!read(connection).unwrap().enabled);
        assert!(matches!(
            set(connection, true, 1),
            GovernorMutationResult::Committed { changed: true, .. }
        ));
        let after = crate::learning::state(connection, KEY).unwrap();
        assert_eq!((after.enabled, after.revision), (true, 2));
        let entities: Vec<String> = connection
            .prepare(
                "SELECT entity_id FROM audit_events WHERE event_type='policy.changed' ORDER BY rowid",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(entities, ["notifications.critical_pressure"; 2]);
        assert!(read(connection).unwrap().enabled);
    }
}
