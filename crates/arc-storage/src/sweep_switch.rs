//! Phase 3 sweep and usage-statistics switches on the existing
//! `policy.set_switch` / `policy.get_switch` route (SRS 15.5).
//!
//! One `policy_states` row per key; a missing row is the key's SRS default at
//! revision 0 ([`GovernorSwitchState::default_for`]). Like the start-rate
//! switch, a set is a compare-and-set on the expected revision without a
//! receipt, and a change appends one `policy.changed` audit row in the same
//! transaction. `sweeper.project_roots` is derived from the registered roots
//! and is written only through [`set_derived`]. Turning `telemetry.enabled`
//! OFF discards the unsent queue in the same transaction (SRS 17.5).
//!
//! [`gate`] is the one guard every destructive sweep step goes through: the
//! Governor master switch, `sweeper.enabled` and `sweeper.scan_only`.
use crate::jobs::{JobError, JobResult};
use arc_ipc::governor::{
    GetGovernorSwitchRequest, GovernorConflictReason, GovernorMutationResult,
    GovernorRejectionReason, GovernorSwitchKey, GovernorSwitchReadResult, GovernorSwitchState,
    SetGovernorSwitchRequest, MAX_SAFE_INTEGER,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction};

/// The `policy_version` recorded with every sweep switch row.
pub const POLICY_VERSION: &str = "sweep.switch.v1";

/// The committed switch; a missing row is the key's default at revision 0.
pub fn state(connection: &Connection, key: GovernorSwitchKey) -> JobResult<GovernorSwitchState> {
    if !key.is_sweep() {
        return Err(JobError::InvalidRequest);
    }
    let raw: Option<(i64, i64, i64)> = connection
        .query_row(
            "SELECT enabled,policy_revision,updated_at FROM policy_states WHERE key=?1",
            [key.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((enabled, revision, updated)) = raw else {
        return Ok(GovernorSwitchState::default_for(key));
    };
    let state = GovernorSwitchState {
        key,
        enabled: match enabled {
            0 => false,
            1 => true,
            _ => return Err(JobError::StorageFailure),
        },
        revision: u64::try_from(revision).map_err(|_| JobError::StorageFailure)?,
        updated_at_ms: Some(u64::try_from(updated).map_err(|_| JobError::StorageFailure)?),
    };
    state
        .is_valid()
        .then_some(state)
        .ok_or(JobError::StorageFailure)
}

/// The current value of one sweep key.
pub fn enabled(connection: &Connection, key: GovernorSwitchKey) -> JobResult<bool> {
    Ok(state(connection, key)?.enabled)
}

fn write(
    tx: &Connection,
    before: &GovernorSwitchState,
    enabled: bool,
    now_ms: u64,
) -> JobResult<GovernorSwitchState> {
    let at = now_ms.max(before.updated_at_ms.unwrap_or(0));
    tx.execute(
        "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at)
         VALUES(?1,?2,?3,?4,?5) ON CONFLICT(key) DO UPDATE SET
         enabled=excluded.enabled,policy_revision=excluded.policy_revision,
         policy_version=excluded.policy_version,updated_at=excluded.updated_at",
        params![
            before.key.as_str(),
            enabled,
            (before.revision + 1) as i64,
            POLICY_VERSION,
            at as i64
        ],
    )?;
    let after = state(tx, before.key)?;
    crate::policy::change_audit::switch(tx, before, &after, at)?;
    if before.key == GovernorSwitchKey::TelemetryEnabled && !enabled {
        crate::telemetry_queue::discard(tx)?;
    }
    Ok(after)
}

/// `None` for keys this module does not own. A compare-and-set on the
/// expected revision; a lost reply is resolved by reading the switch back.
pub(crate) fn set_switch(
    tx: &Transaction<'_>,
    request: &SetGovernorSwitchRequest,
    now_ms: u64,
) -> Option<JobResult<GovernorMutationResult>> {
    request.key.is_sweep().then(|| {
        if request.key == GovernorSwitchKey::SweeperProjectRoots {
            return Err(JobError::InvalidRequest);
        }
        let before = state(tx, request.key)?;
        let mutation_id = request.mutation_id.clone();
        if before.revision != request.expected_revision {
            return Ok(GovernorMutationResult::Conflict {
                mutation_id,
                switch: before,
                reason: GovernorConflictReason::RevisionConflict,
            });
        }
        let changed = before.enabled != request.enabled;
        if !changed {
            return Ok(GovernorMutationResult::Committed {
                mutation_id,
                switch: before,
                changed,
                replayed: false,
            });
        }
        if before.revision == MAX_SAFE_INTEGER {
            return Ok(GovernorMutationResult::Rejected {
                mutation_id,
                switch: before,
                reason: GovernorRejectionReason::RevisionExhausted,
            });
        }
        let after = write(tx, &before, request.enabled, now_ms)?;
        Ok(GovernorMutationResult::Committed {
            mutation_id,
            switch: after,
            changed,
            replayed: false,
        })
    })
}

/// `None` for keys this module does not own. No receipt exists for these
/// switches, so a mutation read-back reports none.
pub(crate) fn read_switch(
    connection: &Connection,
    query: &GetGovernorSwitchRequest,
) -> Option<JobResult<GovernorSwitchReadResult>> {
    query.key.is_sweep().then(|| {
        Ok(GovernorSwitchReadResult {
            switch: state(connection, query.key)?,
            mutation_result: None,
        })
    })
}

/// A daemon-derived change (`sweeper.project_roots` from the registered
/// roots): bumps the revision and audits only when the value changes.
/// Must run inside the caller's transaction.
pub fn set_derived(
    connection: &Connection,
    key: GovernorSwitchKey,
    enabled: bool,
    now_ms: u64,
) -> JobResult<GovernorSwitchState> {
    if connection.is_autocommit() || now_ms > MAX_SAFE_INTEGER {
        return Err(JobError::InvalidTransition);
    }
    let before = state(connection, key)?;
    if before.enabled == enabled {
        return Ok(before);
    }
    if before.revision == MAX_SAFE_INTEGER {
        return Err(JobError::Conflict);
    }
    write(connection, &before, enabled, now_ms)
}

/// Why a destructive sweep step may not run. `ScanOnly` still records
/// candidates and their estimated size (SRS 12.14, AT-SWP-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Allowed,
    GovernorOff,
    SweeperOff,
    ScanOnly,
}
impl Gate {
    pub fn allows_deletion(self) -> bool {
        self == Self::Allowed
    }
    /// Discovery and scan-only recording continue unless a master is OFF.
    pub fn allows_scan(self) -> bool {
        matches!(self, Self::Allowed | Self::ScanOnly)
    }
}

/// The one guard for every destructive sweep step: Governor master ON,
/// `sweeper.enabled` ON and `sweeper.scan_only` OFF. Read inside the
/// transaction that changes ledger state, so a concurrent switch change is
/// either before (and blocks) or after (and finds the claim).
pub fn gate(connection: &Connection) -> JobResult<Gate> {
    if !crate::governor::get_switch(connection)?.enabled {
        return Ok(Gate::GovernorOff);
    }
    if !enabled(connection, GovernorSwitchKey::SweeperEnabled)? {
        return Ok(Gate::SweeperOff);
    }
    if enabled(connection, GovernorSwitchKey::SweeperScanOnly)? {
        return Ok(Gate::ScanOnly);
    }
    Ok(Gate::Allowed)
}

#[cfg(test)]
#[path = "sweep_switch/tests.rs"]
mod tests;
