//! Phase 4 traffic polish Lane B (task-3): TRF-012 disk I/O pressure and
//! TRF-017 port, test-database and emulator/simulator collisions through
//! built `arcctl exec` and a real daemon (`arc-pressure-daemon-fixture`,
//! whose only injected inputs are native samples). Contract:
//! `.arc-verify/phase-4-traffic-polish/contract.md`.
//!
//! The seam: under Normal pressure a Build job with no recognized claim is
//! admitted at once and runs its child once; schema 20 holds the claim
//! table. TRF-012: `disk_io`. TRF-017: `collisions`, `negatives`;
//! both composed with queue-head selection: `head`.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

#[path = "admission_resources/collisions.rs"]
mod collisions;
#[path = "admission_resources/disk_io.rs"]
mod disk_io;
#[path = "admission_resources/head.rs"]
mod head;
#[path = "admission_resources/negatives.rs"]
mod negatives;
#[path = "admission_resources/rig.rs"]
mod rig;

use policy_daemon::{eventually, Mode, PolicyDaemon};
use serde_json::json;

const CARGO: &str = "#!/bin/sh
echo start >> \"$HOME/starts\"
exit 0
";

#[test]
fn seam_a_build_without_claims_is_admitted_at_once_under_normal_pressure() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Pressure).start();
    let tables = daemon.rows(
        "SELECT count(*) AS n FROM sqlite_schema WHERE type='table' AND name='job_resource_claims'",
    );
    assert_eq!(tables[0], json!({"n": 1}));
    daemon.stub("cargo", CARGO);
    let output = daemon.arcctl(&["exec", "--", "cargo", "build"]);
    assert!(output.status.success(), "{output:?}");
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("QUEUED"),
        "{output:?}"
    );
    assert_eq!(
        std::fs::read_to_string(daemon.home.join("starts")).unwrap(),
        "start\n"
    );
    let decisions = eventually(
        "the job's admission decision",
        || {
            daemon.rows(
                "SELECT d.decision, d.reason_code FROM policy_decisions d
                 JOIN jobs j ON j.id=d.job_id WHERE j.job_class='BUILD' ORDER BY d.rowid",
            )
        },
        |rows| !rows.is_empty(),
    );
    assert_eq!(
        decisions[0],
        json!({"decision": "admit", "reason_code": "admitted"})
    );
}

/// TRF-012 item 1 (see `disk_io`).
#[test]
fn trf012_new_build_and_test_wait_under_high_disk_io_and_resume_when_it_drops() {
    let _serial = coordination::serial();
    disk_io::new_build_and_test_wait_under_high_disk_io_and_resume_when_it_drops();
}

/// TRF-017 items 1-3 and the release (see `collisions`).
#[test]
fn trf017_port_database_and_simulator_collisions_wait_redacted_and_are_granted_once_on_release() {
    let _serial = coordination::serial();
    collisions::port_database_and_simulator_collisions_wait_redacted_and_are_granted_once_on_release();
}

/// TRF-017 negatives and concurrency (see `negatives`).
#[test]
fn trf017_distinct_claims_run_concurrently_and_non_port_flags_or_build_urls_never_wait() {
    let _serial = coordination::serial();
    negatives::distinct_claims_run_concurrently_and_non_port_flags_or_build_urls_never_wait();
}

/// TRF-012/TRF-017 composed with queue-head selection (see `head`).
#[test]
fn trf012_trf017_a_held_job_never_stalls_unrelated_jobs_queued_behind_it() {
    let _serial = coordination::serial();
    head::a_held_job_never_stalls_unrelated_jobs_queued_behind_it();
}
