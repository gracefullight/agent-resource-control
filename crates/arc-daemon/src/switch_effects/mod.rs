//! Switch-catalogue contract: the per-key effects of a `policy.set_switch`
//! change, dispatched by lane, one file per lane:
//!
//! - `traffic.rs` (Lane A): `traffic.enabled`, `traffic.detect_*`;
//! - `startup.rs` (Lane B): `startup.daemon`, `startup.desktop`, and
//!   `meter.enabled`;
//! - `cleanup.rs` (Lane C): `notifications.cleanup`.
//!
//! Order, inside the writer's IMMEDIATE transaction (so no other write can
//! move the revision in between), for a request that would change the
//! switch (current revision == expected, value differs, revision not
//! exhausted):
//!
//! 1. [`before_commit`] runs the lane's pre-commit effect (Lane B: the
//!    launchctl enable/disable). A refusal returns `Rejected` with the
//!    lane's reason and the UNCHANGED stored switch; nothing is written.
//! 2. The storage compare-and-set and its `policy.changed` row; COMMIT.
//! 3. [`Prepared::after_commit`] runs the lane's post-commit effect when
//!    the result is `Committed { changed: true }`; otherwise (a lost CAS,
//!    a storage error or a failed COMMIT) [`Prepared::compensate`] undoes
//!    the pre-commit effect (Lane B: the opposite launchctl call).
//!
//! Every other key, and every request that would not change the switch,
//! has no effect. No effect ever signals or terminates a running job.
use arc_ipc::governor::{
    GetGovernorSwitchRequest, GovernorMutationResult, GovernorRejectionReason, GovernorSwitchKey,
    GovernorSwitchState, SetGovernorSwitchRequest, MAX_SAFE_INTEGER,
};
use arc_storage::jobs::JobResult;
use rusqlite::Connection;

mod cleanup;
mod startup;
mod traffic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lane {
    Traffic,
    Startup,
    Cleanup,
}

fn lane(key: GovernorSwitchKey) -> Option<Lane> {
    use GovernorSwitchKey as K;
    match key {
        K::TrafficEnabled | K::DetectBuild | K::DetectTest | K::DetectLint => Some(Lane::Traffic),
        K::StartupDaemon | K::StartupDesktop | K::MeterEnabled => Some(Lane::Startup),
        K::CleanupNotifications => Some(Lane::Cleanup),
        _ => None,
    }
}

/// A pre-commit effect that ran and must be either confirmed or undone.
#[derive(Debug)]
pub(crate) struct Prepared {
    lane: Lane,
    key: GovernorSwitchKey,
    enabled: bool,
}

/// Step 1. `Ok(None)`: no effect applies. `Ok(Some)`: the pre-commit
/// effect ran. `Err(result)`: the lane refused; publish `result` as is.
pub(crate) fn before_commit(
    connection: &Connection,
    request: &SetGovernorSwitchRequest,
) -> JobResult<Result<Option<Prepared>, GovernorMutationResult>> {
    let Some(lane) = lane(request.key) else {
        return Ok(Ok(None));
    };
    let before: GovernorSwitchState = arc_storage::governor::read_switch(
        connection,
        &GetGovernorSwitchRequest {
            key: request.key,
            mutation_id: None,
        },
    )?
    .switch;
    if before.revision != request.expected_revision
        || before.enabled == request.enabled
        || before.revision == MAX_SAFE_INTEGER
    {
        return Ok(Ok(None));
    }
    let refused = |reason: GovernorRejectionReason| GovernorMutationResult::Rejected {
        mutation_id: request.mutation_id.clone(),
        switch: before.clone(),
        reason,
    };
    let outcome = match lane {
        Lane::Traffic => traffic::before_commit(request.key, request.enabled),
        Lane::Startup => startup::before_commit(request.key, request.enabled),
        Lane::Cleanup => cleanup::before_commit(request.key, request.enabled),
    };
    Ok(match outcome {
        Ok(()) => Ok(Some(Prepared {
            lane,
            key: request.key,
            enabled: request.enabled,
        })),
        Err(reason) => Err(refused(reason)),
    })
}

impl Prepared {
    /// Step 3 after COMMIT: confirm on a committed change, else undo.
    pub(crate) fn after_commit(self, connection: &Connection, result: &GovernorMutationResult) {
        if matches!(
            result,
            GovernorMutationResult::Committed { changed: true, .. }
        ) {
            match self.lane {
                Lane::Traffic => traffic::after_commit(connection, self.key, self.enabled),
                Lane::Startup => startup::after_commit(connection, self.key, self.enabled),
                Lane::Cleanup => cleanup::after_commit(connection, self.key, self.enabled),
            }
        } else {
            self.compensate();
        }
    }

    /// Step 3 when nothing was committed: undo the pre-commit effect.
    pub(crate) fn compensate(self) {
        match self.lane {
            Lane::Traffic => traffic::compensate(self.key, self.enabled),
            Lane::Startup => startup::compensate(self.key, self.enabled),
            Lane::Cleanup => cleanup::compensate(self.key, self.enabled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use GovernorSwitchKey as K;

    #[test]
    fn every_catalogue_key_has_exactly_one_lane_and_no_other_key_has_one() {
        for key in K::CATALOGUE {
            assert!(lane(key).is_some(), "{key:?}");
        }
        for key in [K::GovernorEnabled, K::StartRateControl, K::LearningEnabled]
            .into_iter()
            .chain(K::SWEEP)
            .chain(K::NOTIFICATIONS)
            .chain(K::DIAGNOSTICS)
        {
            assert_eq!(lane(key), None, "{key:?}");
        }
    }
}
