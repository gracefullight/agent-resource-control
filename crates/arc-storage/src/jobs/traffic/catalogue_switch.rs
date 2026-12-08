//! Switch-catalogue Lane A: whether a new Build, Test or Lint/Typecheck job
//! gets admission and queueing (`.arc-verify/switch-catalogue/contract.md`).
//!
//! Admission needs all three committed switches, read in the caller's
//! decision transaction:
//!
//! - `governor.enabled`, the master (SRS 7.3 L622, 15.5 L2126);
//! - `traffic.enabled`, "local job admission/queue" (SRS 15.5 L2128);
//! - the class's `traffic.detect_*` (SRS 15.5 L2129-L2131). This module is
//!   the job path's detection gate, after every client refinement: a new
//!   Traffic enqueue of such a class answers BYPASSED (reason UNKNOWN,
//!   [`detection_off`]) before anything is written; `arcctl exec` then
//!   registers it UNKNOWN/OBSERVE with reason `DETECTION_DISABLED_BY_SWITCH`
//!   without a queue entry or permit. The admission check also keeps a job enqueued before a
//!   concurrent OFF commit from being queued. `arcctl classify` reads the
//!   same switch (`arc-cli exec/detection_gate.rs`).
//!
//! A switch OFF only withholds admission: it never signals a running job and,
//! with the Governor ON, never releases a permit already held
//! (`governor::prepare`; SRS 7.3 L623).
use super::JobResult;
use arc_ipc::{governor::GovernorSwitchKey, Classification, JobClass};
use rusqlite::Connection;

/// The `traffic.detect_*` key that governs detection of `class`, if any.
pub fn detection_key(class: JobClass) -> Option<GovernorSwitchKey> {
    match class {
        JobClass::Build => Some(GovernorSwitchKey::DetectBuild),
        JobClass::Test => Some(GovernorSwitchKey::DetectTest),
        JobClass::Lint | JobClass::Typecheck => Some(GovernorSwitchKey::DetectLint),
        _ => None,
    }
}

/// Whether `classification`'s class has a detection switch committed OFF.
pub(crate) fn detection_off(
    connection: &Connection,
    classification: &Classification,
) -> JobResult<bool> {
    match detection_key(classification.classification) {
        Some(key) => Ok(!crate::learning::state(connection, key)?.enabled),
        None => Ok(false),
    }
}

/// `traffic.enabled` and the class's detection switch, both committed.
/// The Governor master is the caller's own read.
pub(super) fn traffic_admits(connection: &Connection, class: JobClass) -> JobResult<bool> {
    let enabled = |key| crate::learning::state(connection, key).map(|state| state.enabled);
    if !enabled(GovernorSwitchKey::TrafficEnabled)? {
        return Ok(false);
    }
    match detection_key(class) {
        Some(key) => enabled(key),
        None => Ok(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::governor::{GovernorMutationResult, SetGovernorSwitchRequest};

    fn set(connection: &mut Connection, key: GovernorSwitchKey, enabled: bool) {
        let revision = crate::learning::state(connection, key).unwrap().revision;
        let tx = connection.transaction().unwrap();
        let result = crate::governor::set_switch(
            &tx,
            &SetGovernorSwitchRequest {
                key,
                enabled,
                expected_revision: revision,
                mutation_id: format!("{revision}-{}", "a".repeat(32)),
            },
            1_000 + revision,
        )
        .unwrap();
        tx.commit().unwrap();
        assert!(
            matches!(
                result,
                GovernorMutationResult::Committed { changed: true, .. }
            ),
            "{result:?}"
        );
    }

    #[test]
    fn each_switch_withholds_admission_only_for_its_own_classes() {
        let mut db = crate::gc_ledger::tests::TempDb::new("lane-a-traffic-switch");
        let connection = db.connection();
        let classes = [
            JobClass::Build,
            JobClass::Test,
            JobClass::Lint,
            JobClass::Typecheck,
        ];
        // Every key at its SRS 15.5 default ON: every class is admitted.
        for class in classes {
            assert!(traffic_admits(connection, class).unwrap(), "{class:?}");
        }
        for key in [
            GovernorSwitchKey::DetectBuild,
            GovernorSwitchKey::DetectTest,
            GovernorSwitchKey::DetectLint,
        ] {
            set(connection, key, false);
            for class in classes {
                assert_eq!(
                    traffic_admits(connection, class).unwrap(),
                    detection_key(class) != Some(key),
                    "{key:?} OFF, {class:?}"
                );
            }
            set(connection, key, true);
        }
        set(connection, GovernorSwitchKey::TrafficEnabled, false);
        for class in classes {
            assert!(!traffic_admits(connection, class).unwrap(), "{class:?}");
        }
        set(connection, GovernorSwitchKey::TrafficEnabled, true);
        for class in classes {
            assert!(traffic_admits(connection, class).unwrap(), "{class:?}");
        }
        // Only the class's own switch bypasses a new enqueue.
        let build = Classification {
            classification: JobClass::Build,
            locality: arc_ipc::Locality::HostLocal,
            reason: arc_ipc::Reason::CargoBuild,
            uncertainty: arc_ipc::Uncertainty::None,
        };
        assert!(!detection_off(connection, &build).unwrap());
        set(connection, GovernorSwitchKey::DetectTest, false);
        assert!(!detection_off(connection, &build).unwrap());
        set(connection, GovernorSwitchKey::DetectBuild, false);
        assert!(detection_off(connection, &build).unwrap());
        let disabled = Classification::detection_disabled();
        assert!(!detection_off(connection, &disabled).unwrap());
        // Unclassified work has no detection switch.
        assert_eq!(detection_key(JobClass::Unknown), None);
        assert_eq!(detection_key(JobClass::RemoteCi), None);
    }
}
