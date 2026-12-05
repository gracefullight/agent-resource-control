//! `traffic.start_rate_control` item 3 on the user's path: OFF lifts the
//! start-rate hold and ON restores it, with one permit and one child start
//! per job, asserted from recorded rows and the fixture's start marker.
use super::rig::{eventually, Rig, Spawn};
use crate::policy_daemon::Mode;
use arc_ipc::governor::{
    decode_mutation_result, GovernorMutationResult, GovernorSwitchKey, SetGovernorSwitchRequest,
    OPERATION_SET_SWITCH,
};
use serde_json::json;
use std::time::{Duration, Instant};

const KEY: &str = "traffic.start_rate_control";

/// Recorded start-rate holds of `job` (raw reason `start_rate`).
fn holds(rig: &Rig, job: &str) -> u64 {
    rig.scalar(&format!(
        "SELECT count(*) FROM policy_decisions WHERE job_id='{job}' AND transition_key LIKE '[\"start_rate\"%'"
    ))
    .as_u64()
    .unwrap()
}

/// `policy.set_switch`, the operation behind the Settings "Smooth Job
/// Bursts" switch (`arcctl switch` does not list this key): one
/// compare-and-set from `base`.
fn set(rig: &Rig, enabled: bool, base: u64) {
    let request = SetGovernorSwitchRequest {
        key: GovernorSwitchKey::StartRateControl,
        enabled,
        expected_revision: base,
        mutation_id: format!("{base}-{:032x}", base + 1),
    };
    let mut wire = arc_ipc::Request::new("policy-foreground", OPERATION_SET_SWITCH);
    wire.payload = json!(request);
    let mut session = arc_ipc::client::Session::connect_until(
        &rig.daemon.fixture.socket,
        Instant::now() + Duration::from_secs(10),
        &|| false,
        None,
    )
    .unwrap();
    let reply = session.exchange(&wire, &|| false).unwrap();
    let result = decode_mutation_result(&reply, &request).unwrap();
    assert!(
        matches!(
            result,
            GovernorMutationResult::Committed { changed: true, ref switch, .. }
                if switch.enabled == enabled && switch.revision == base + 1
        ),
        "{result:?}"
    );
}

fn permits(rig: &Rig, job: &str) -> u64 {
    rig.scalar(&format!(
        "SELECT count(*) FROM permits WHERE job_id='{job}'"
    ))
    .as_u64()
    .unwrap()
}

/// A Build bucket of one token refilled once a minute: after one Build
/// start no token is due during the test. With the switch OFF the next
/// Build is granted at once without a hold; switched ON, the next Build is
/// held QUEUED with the start-rate reason and no permit or start; switched
/// OFF again, that held Build's own poll is granted exactly once.
#[test]
fn start_rate_control_off_lifts_the_hold_and_on_restores_it_with_one_permit_and_one_start() {
    let _serial = crate::coordination::serial();
    let mut rig = Rig::start(
        Mode::Production,
        &json!({}),
        &[
            ("ARC_TRAFFIC_START_RATE_PER_MINUTE", "build=1"),
            ("ARC_TRAFFIC_START_BURST", "build=1"),
        ],
    );
    // The burst token: granted, run once.
    let first = rig.spawn(Spawn::new("build", "work").unheld());
    let first = first.finish();
    assert_eq!((permits(&rig, &first), rig.starts()), (1, 1));

    // OFF: a start beyond the class tokens, granted without a hold.
    set(&rig, false, 0);
    let lifted = rig.spawn(Spawn::new("build", "work").unheld()).finish();
    assert_eq!(holds(&rig, &lifted), 0);
    assert_eq!(permits(&rig, &lifted), 1);
    assert_eq!(rig.starts(), 2);
    assert!(rig.admits(&lifted).iter().any(|r| r == "admitted"));

    // ON: the hold returns. QUEUED, no permit, no child start.
    set(&rig, true, 1);
    let held = rig.spawn(Spawn::new("build", "work").unheld());
    eventually(
        "the start-rate hold",
        || (rig.entry_state(&held.job), holds(&rig, &held.job)),
        |(state, holds)| state == "QUEUED" && *holds >= 1,
    );
    assert_eq!(permits(&rig, &held.job), 0);
    assert_eq!(rig.starts(), 2);

    // OFF again: the held job's next poll is granted once and starts once.
    set(&rig, false, 2);
    let held = held.finish();
    assert_eq!(permits(&rig, &held), 1);
    assert_eq!(rig.starts(), 3);
    assert_eq!(
        rig.scalar(&format!(
            "SELECT count(DISTINCT permit_generation) FROM policy_decisions WHERE job_id='{held}' AND decision='admit'"
        )),
        json!(1),
        "one grant"
    );
    assert_eq!(
        rig.daemon.policy_changes(KEY),
        [
            json!({"before": 1, "after": 0}),
            json!({"before": 0, "after": 1}),
            json!({"before": 1, "after": 0}),
        ]
    );
}
