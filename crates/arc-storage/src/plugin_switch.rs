//! Lane A: the per-vendor switch `plugins.switch.v1` (VND-014, VND-007).
//!
//! One `policy_states` row per vendor ARC installs into, keyed by
//! [`storage_key`] (`plugins.<vendor-id>.enabled`); a missing row is ON at
//! revision 0, exactly like the Governor switch in [`crate::governor`]. The
//! key column has no CHECK, so no migration or schema pin changes. Reads
//! never fabricate a state from corrupt data; the daemon's existing writer
//! owns mutations and appends one `policy.changed` audit row per change.
use crate::{
    audit::{self, Class, Event, Severity},
    jobs::{JobError, JobResult},
};
pub use arc_ipc::plugins::switch::storage_key;
use arc_ipc::plugins::{
    switch::{is_switchable, PluginSwitchMutation, PluginSwitchState, SetPluginSwitchRequest},
    VendorId,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::json;

/// The `policy_version` recorded with every switch row.
pub const POLICY_VERSION: &str = "plugins.switch.v1";
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// The committed switch of one vendor ARC installs into. A missing row is
/// the default ON state; corrupt data and SQL failure are errors.
pub fn get(connection: &Connection, vendor: VendorId) -> JobResult<PluginSwitchState> {
    if !is_switchable(vendor) {
        return Err(JobError::InvalidRequest);
    }
    let raw: Option<(i64, i64, i64)> = connection
        .query_row(
            "SELECT enabled,policy_revision,updated_at FROM policy_states WHERE key=?1",
            [storage_key(vendor)],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((enabled, revision, updated_at_ms)) = raw else {
        return Ok(PluginSwitchState::default_on(vendor));
    };
    let state = PluginSwitchState {
        vendor,
        enabled: match enabled {
            0 => false,
            1 => true,
            _ => return Err(JobError::StorageFailure),
        },
        revision: u64::try_from(revision).map_err(|_| JobError::StorageFailure)?,
        updated_at_ms: Some(u64::try_from(updated_at_ms).map_err(|_| JobError::StorageFailure)?),
    };
    state
        .is_valid()
        .then_some(state)
        .ok_or(JobError::StorageFailure)
}

fn audited(state: &PluginSwitchState) -> serde_json::Value {
    json!({
        "enabled": state.enabled,
        "revision": state.revision,
        "updated_at_ms": state.updated_at_ms,
    })
}

/// Apply one `plugins.switch.v1.set` inside the caller's transaction. A
/// change bumps the revision and appends exactly one `policy.changed` row
/// with the before and after values; setting the current value writes
/// nothing. Tentative until the caller commits.
pub fn set(
    tx: &Transaction<'_>,
    request: &SetPluginSwitchRequest,
    now_ms: u64,
) -> JobResult<PluginSwitchMutation> {
    if now_ms > MAX_SAFE_INTEGER {
        return Err(JobError::InvalidRequest);
    }
    let before = get(tx, request.vendor)?;
    let changed = before.enabled != request.enabled;
    if changed && before.revision == MAX_SAFE_INTEGER {
        return Err(JobError::Conflict);
    }
    let after = if changed {
        let at = now_ms.max(before.updated_at_ms.unwrap_or(0));
        let key = storage_key(request.vendor);
        tx.execute(
            "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at)
             VALUES(?1,?2,?3,?4,?5) ON CONFLICT(key) DO UPDATE SET enabled=excluded.enabled,
             policy_revision=excluded.policy_revision,policy_version=excluded.policy_version,
             updated_at=excluded.updated_at",
            params![
                key,
                request.enabled,
                (before.revision + 1) as i64,
                POLICY_VERSION,
                at as i64
            ],
        )?;
        let after = get(tx, request.vendor)?;
        audit::append(
            tx,
            &Event {
                class: Class::PolicyChanged,
                severity: Severity::Info,
                entity_id: Some(key.clone()),
                payload_redacted: Some(json!({
                    "key": key,
                    "vendor": request.vendor,
                    "before": audited(&before),
                    "after": audited(&after),
                })),
                created_at_ms: at.min(arc_ipc::jobs::MAX_TIMESTAMP),
            },
        )?;
        after
    } else {
        before.clone()
    };
    let mutation = PluginSwitchMutation {
        vendor: request.vendor,
        before: before.enabled,
        after: after.enabled,
        changed,
        switch: after,
    };
    mutation
        .is_valid_for(request)
        .then_some(mutation)
        .ok_or(JobError::StorageFailure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::plugins::switch::SWITCHABLE;
    use rusqlite::TransactionBehavior;

    struct TempDb(std::path::PathBuf, Option<Connection>);
    impl TempDb {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "arc-plugin-switch-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            let connection = crate::test_open::migrated(&dir.join("db")).unwrap();
            Self(dir, Some(connection))
        }
        fn connection(&mut self) -> &mut Connection {
            self.1.as_mut().unwrap()
        }
    }
    impl Drop for TempDb {
        fn drop(&mut self) {
            drop(self.1.take());
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn apply(
        connection: &mut Connection,
        vendor: VendorId,
        enabled: bool,
        at: u64,
    ) -> PluginSwitchMutation {
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let mutation = set(&tx, &SetPluginSwitchRequest { vendor, enabled }, at).unwrap();
        tx.commit().unwrap();
        mutation
    }

    fn audit_rows(connection: &Connection) -> Vec<(String, serde_json::Value)> {
        connection
            .prepare("SELECT entity_id,payload_redacted_json FROM audit_events WHERE event_type='policy.changed' ORDER BY rowid")
            .unwrap()
            .query_map([], |row| {
                Ok((row.get(0)?, serde_json::from_str(&row.get::<_, String>(1)?).unwrap()))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn each_vendor_is_on_by_default_and_only_switchable_vendors_have_a_switch() {
        let mut db = TempDb::new();
        for vendor in VendorId::ALL {
            let state = get(db.connection(), vendor);
            if is_switchable(vendor) {
                assert_eq!(state, Ok(PluginSwitchState::default_on(vendor)));
            } else {
                assert_eq!(state, Err(JobError::InvalidRequest), "{vendor:?}");
            }
        }
    }

    #[test]
    fn every_switchable_vendor_switches_independently_under_its_own_key() {
        let mut db = TempDb::new();
        for (n, vendor) in SWITCHABLE.into_iter().enumerate() {
            let off = apply(db.connection(), vendor, false, 10 + n as u64);
            assert!(off.changed && !off.after, "{vendor:?}");
        }
        for vendor in SWITCHABLE {
            let state = get(db.connection(), vendor).unwrap();
            assert!(!state.enabled && state.revision == 1, "{vendor:?}");
        }
        let keys: Vec<String> = audit_rows(db.connection())
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert_eq!(
            keys,
            SWITCHABLE.map(|v| format!("plugins.{}.enabled", v.as_str()))
        );
    }

    #[test]
    fn a_change_writes_exactly_one_policy_changed_row_with_before_and_after() {
        let mut db = TempDb::new();
        let off = apply(db.connection(), VendorId::Cursor, false, 10);
        assert_eq!(
            off,
            PluginSwitchMutation {
                vendor: VendorId::Cursor,
                before: true,
                after: false,
                changed: true,
                switch: PluginSwitchState {
                    vendor: VendorId::Cursor,
                    enabled: false,
                    revision: 1,
                    updated_at_ms: Some(10),
                },
            }
        );
        // Setting the current value changes and audits nothing.
        let again = apply(db.connection(), VendorId::Cursor, false, 11);
        assert!(!again.changed);
        assert_eq!(again.switch, off.switch);
        // Only Cursor changed; every other switchable vendor stays ON.
        for vendor in SWITCHABLE.into_iter().filter(|v| *v != VendorId::Cursor) {
            assert_eq!(
                get(db.connection(), vendor),
                Ok(PluginSwitchState::default_on(vendor))
            );
        }
        let on = apply(db.connection(), VendorId::Cursor, true, 5);
        assert_eq!(on.switch.revision, 2);
        // The clock never moves a stored timestamp backwards.
        assert_eq!(on.switch.updated_at_ms, Some(10));
        let rows = audit_rows(db.connection());
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].0, "plugins.cursor.enabled");
        assert_eq!(
            rows[0].1,
            json!({
                "key": "plugins.cursor.enabled",
                "vendor": "cursor",
                "before": {"enabled": true, "revision": 0, "updated_at_ms": null},
                "after": {"enabled": false, "revision": 1, "updated_at_ms": 10},
            })
        );
        assert_eq!(rows[1].1["before"]["enabled"], json!(false));
        assert_eq!(rows[1].1["after"]["enabled"], json!(true));
    }

    #[test]
    fn a_rolled_back_change_leaves_neither_switch_nor_audit_row() {
        let mut db = TempDb::new();
        let connection = db.connection();
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        set(
            &tx,
            &SetPluginSwitchRequest {
                vendor: VendorId::Codex,
                enabled: false,
            },
            3,
        )
        .unwrap();
        drop(tx);
        assert_eq!(
            get(connection, VendorId::Codex),
            Ok(PluginSwitchState::default_on(VendorId::Codex))
        );
        assert!(audit_rows(connection).is_empty());
    }

    #[test]
    fn corrupt_rows_are_errors_never_a_fabricated_state() {
        let mut db = TempDb::new();
        let connection = db.connection();
        for (enabled, revision) in [(2, 1), (0, -1)] {
            connection
                .execute(
                    "INSERT OR REPLACE INTO policy_states(key,enabled,policy_revision,updated_at) VALUES('plugins.codex.enabled',?1,?2,1)",
                    params![enabled, revision],
                )
                .unwrap();
            assert_eq!(
                get(connection, VendorId::Codex),
                Err(JobError::StorageFailure)
            );
        }
    }
}
