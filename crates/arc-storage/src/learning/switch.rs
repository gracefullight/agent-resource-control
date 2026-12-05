//! `learning.enabled`, `traffic.adaptive` and `traffic.foreground_priority`
//! (`GovernorSwitchKey::is_phase4`) on the existing
//! `policy.set_switch` / `policy.get_switch` route (SRS 15.5, 15.7).
//!
//! One `policy_states` row per key; a missing row is the default ON at
//! revision 0. Like the start-rate and sweep switches, a set is a
//! compare-and-set on the expected revision without a receipt, and a change
//! appends exactly one `policy.changed` audit row in the same transaction.
use crate::jobs::{JobError, JobResult};
use arc_ipc::governor::{
    GetGovernorSwitchRequest, GovernorConflictReason, GovernorMutationResult,
    GovernorRejectionReason, GovernorSwitchKey, GovernorSwitchReadResult, GovernorSwitchState,
    SetGovernorSwitchRequest, MAX_SAFE_INTEGER,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction};

/// The `policy_version` recorded with every learning switch row.
pub const POLICY_VERSION: &str = "policy.learning.switch.v1";

/// The committed switch; a missing row is the key's default at revision 0.
pub fn state(connection: &Connection, key: GovernorSwitchKey) -> JobResult<GovernorSwitchState> {
    if !key.is_phase4() {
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

/// `None` for keys this module does not own.
pub(crate) fn set_switch(
    tx: &Transaction<'_>,
    request: &SetGovernorSwitchRequest,
    now_ms: u64,
) -> Option<JobResult<GovernorMutationResult>> {
    request.key.is_phase4().then(|| {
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
        let at = now_ms.max(before.updated_at_ms.unwrap_or(0));
        tx.execute(
            "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at)
             VALUES(?1,?2,?3,?4,?5) ON CONFLICT(key) DO UPDATE SET
             enabled=excluded.enabled,policy_revision=excluded.policy_revision,
             policy_version=excluded.policy_version,updated_at=excluded.updated_at",
            params![
                request.key.as_str(),
                request.enabled,
                (before.revision + 1) as i64,
                POLICY_VERSION,
                at as i64
            ],
        )?;
        let after = state(tx, request.key)?;
        crate::policy::change_audit::switch(tx, &before, &after, at)?;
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
    query.key.is_phase4().then(|| {
        Ok(GovernorSwitchReadResult {
            switch: state(connection, query.key)?,
            mutation_result: None,
        })
    })
}
