//! Switch catalogue `meter.enabled` closing item 3 (SRS 15.5 L2127,
//! L2128): with usage metering paused, the host pressure sampling that
//! admission safety needs continues, so Traffic still holds a new job under
//! a Critical reading. Built `arcctl exec`, a real
//! `arc-pressure-daemon-fixture` (only the native memory pressure is
//! injected) and an offline `cargo` stub on an explicit PATH.
use crate::{
    child_watchdog, coordination,
    policy_daemon::{eventually, Mode, PolicyDaemon},
};
use serde_json::{json, Value};
use std::process::Stdio;

/// The Meter's published memory-pressure reading equals `value`.
fn reads(daemon: &PolicyDaemon, value: &str) {
    eventually(
        &format!("the Meter reads {value}"),
        || daemon.json(&["meter", "snapshot"]),
        |s| s["host"]["memory_pressure"]["reading"]["value"] == value,
    );
}

fn scalar(daemon: &PolicyDaemon, sql: &str) -> Value {
    daemon
        .rows(sql)
        .pop()
        .map_or(Value::Null, |row| row["v"].clone())
}

/// `meter.enabled` committed OFF (one `policy.changed` row; the measurement
/// read says paused). A Critical reading is then still published, and a new
/// `cargo build` through built `arcctl exec` is QUEUED with a
/// `wait`/`memory_pressure` decision and no permit. Back to Normal, the same
/// job is admitted on a permit and exits with its own status. While paused,
/// that job adds no Meter sample.
#[test]
fn meter_enabled_off_a_critical_reading_still_holds_a_new_job_and_normal_admits_it() {
    let _serial = coordination::serial();
    let prepared = PolicyDaemon::prepare(Mode::Pressure);
    prepared.stub("cargo", "#!/bin/sh\nexit 7\n");
    let daemon = prepared.start();

    let off = daemon.json(&["switch", "set", "meter.enabled", "off"]);
    assert_eq!(off["status"], "COMMITTED", "{off}");
    assert_eq!(off["switch"]["revision"], 1, "{off}");
    assert_eq!(daemon.policy_changes("meter.enabled").len(), 1);
    assert_eq!(daemon.json(&["meter", "measurement"])["enabled"], false);

    daemon.set_pressure("Critical");
    reads(&daemon, "critical");

    let mut command = daemon.arcctl_command(&["exec", "--", "cargo", "build"]);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut job = child_watchdog::Owned::spawn(&mut command).unwrap();
    let id = eventually(
        "the held job's id",
        || scalar(&daemon, "SELECT id AS v FROM jobs"),
        Value::is_string,
    );
    let id = id.as_str().unwrap();
    eventually(
        "the job QUEUED with a memory-pressure wait",
        || {
            scalar(
                &daemon,
                &format!(
                    "SELECT (SELECT state FROM traffic_entries WHERE job_id='{id}')
                         || '/' || (SELECT count(*) FROM policy_decisions WHERE job_id='{id}'
                                    AND decision='wait' AND reason_code='memory_pressure') AS v"
                ),
            )
        },
        |v| {
            v.as_str()
                .and_then(|v| v.strip_prefix("QUEUED/"))
                .is_some_and(|n| n != "0")
        },
    );
    assert_eq!(
        scalar(
            &daemon,
            &format!("SELECT count(*) AS v FROM permits WHERE job_id='{id}'")
        ),
        json!(0)
    );

    daemon.set_pressure("Normal");
    let exit = job.wait("arcctl exec cargo build").unwrap();
    assert_eq!(exit.code(), Some(7), "the job's own status: {exit:?}");
    assert_eq!(
        scalar(
            &daemon,
            &format!("SELECT count(*) AS v FROM permits WHERE job_id='{id}'")
        ),
        json!(1)
    );
    assert_eq!(
        scalar(
            &daemon,
            &format!("SELECT count(*) AS v FROM resource_samples WHERE job_id='{id}'")
        ),
        json!(0),
        "no Meter sample while paused"
    );
    assert_eq!(daemon.json(&["meter", "measurement"])["enabled"], false);
}
