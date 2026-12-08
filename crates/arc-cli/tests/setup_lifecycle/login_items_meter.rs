//! Switch-catalogue Lane B: `meter.enabled` (SRS 15.5 L2127; closing list
//! `meter.enabled` items 2-5 and S4) through built `arcctl exec`,
//! `arcctl switch`, `arcctl meter` and a real `arc-daemon` with the Meter's
//! 1 s active cadence. Each assertion that a write stopped has a positive
//! control in the same test showing the same write while ON.
use crate::{
    child_watchdog, coordination,
    policy_daemon::{eventually, Mode, PolicyDaemon},
    rig::has_child,
};
use serde_json::Value;
use std::process::Stdio;

/// A `cargo` stub whose job runs until its stdin closes.
const CARGO: &str = "#!/bin/sh\nexec /bin/cat\n";

fn scalar(daemon: &PolicyDaemon, sql: &str) -> Value {
    daemon
        .rows(sql)
        .first()
        .and_then(|row| row.as_object()?.values().next().cloned())
        .unwrap_or(Value::Null)
}

fn count(daemon: &PolicyDaemon, sql: &str) -> i64 {
    scalar(daemon, sql)
        .as_i64()
        .unwrap_or_else(|| panic!("{sql}"))
}

fn job_ids(daemon: &PolicyDaemon) -> Vec<String> {
    daemon
        .rows("SELECT id FROM jobs ORDER BY rowid")
        .iter()
        .map(|row| row["id"].as_str().unwrap().to_owned())
        .collect()
}

/// `arcctl exec -- cargo build` with a closed stdin: one short job, whose
/// exit status must be unchanged. Returns its job ID.
fn short_job(daemon: &PolicyDaemon) -> String {
    let before = job_ids(daemon);
    let output = daemon.arcctl(&["exec", "--", "cargo", "build"]);
    assert!(output.status.success(), "{output:?}");
    let after = job_ids(daemon);
    let new: Vec<_> = after.iter().filter(|id| !before.contains(id)).collect();
    assert_eq!(new.len(), 1, "{before:?} -> {after:?}");
    new[0].clone()
}

fn reported(daemon: &PolicyDaemon, job: &str) -> bool {
    count(
        daemon,
        &format!(
            "SELECT count(*) AS n FROM job_meter_summaries WHERE job_id='{job}' AND report_json IS NOT NULL"
        ),
    ) == 1
}

fn samples(daemon: &PolicyDaemon, job: &str) -> i64 {
    count(
        daemon,
        &format!("SELECT count(*) AS n FROM resource_samples WHERE job_id='{job}'"),
    )
}

fn tree(daemon: &PolicyDaemon, job: &str) -> Value {
    scalar(
        daemon,
        &format!("SELECT process_tree_json AS t FROM job_meter_summaries WHERE job_id='{job}'"),
    )
}

/// Learning samples: the statistics, prediction-error, window-observation,
/// foreground and per-job learning receipt rows the Meter's completion and
/// running hooks write.
const LEARNING: &str = "SELECT (SELECT count(*) FROM policy_learning_stats)
    + (SELECT count(*) FROM policy_prediction_errors)
    + (SELECT count(*) FROM policy_job_observations)
    + (SELECT count(*) FROM policy_foreground_state)
    + (SELECT count(*) FROM policy_states WHERE key LIKE 'policy.learning.%') AS n";

fn set(daemon: &PolicyDaemon, on: bool) -> Value {
    let reply = daemon.json(&[
        "switch",
        "set",
        "meter.enabled",
        if on { "on" } else { "off" },
    ]);
    assert_eq!(reply["status"], "COMMITTED", "{reply}");
    assert_eq!(reply["switch"]["enabled"], on, "{reply}");
    reply
}

fn sequence(daemon: &PolicyDaemon) -> u64 {
    let snapshot = daemon.json(&["meter", "snapshot"]);
    // Host pressure sampling for admission keeps publishing readings.
    assert!(
        snapshot["host"]["memory_pressure"]["reading"].is_object(),
        "{snapshot}"
    );
    snapshot["sequence"].as_u64().unwrap()
}

/// Wait until the Meter has published two more snapshots, so at least one
/// whole post-publication sampler pass ran after the switch committed.
fn two_more_samples(daemon: &PolicyDaemon) {
    let start = sequence(daemon);
    eventually(
        "two more Meter publications",
        || sequence(daemon),
        |seq| *seq >= start + 2,
    );
}

#[test]
fn meter_enabled_off_pauses_job_readings_reports_and_learning_keeps_data_pressure_and_jobs_and_on_resumes(
) {
    let _serial = coordination::serial();
    let prepared = PolicyDaemon::prepare(Mode::Production).with_env("ARC_METER_ACTIVE_1S", "1");
    prepared.stub("cargo", CARGO);
    let daemon = prepared.start();

    // Positive control, ON: a short job's terminal Meter report is recorded.
    let control = short_job(&daemon);
    eventually(
        "the ON job's Meter report",
        || reported(&daemon, &control),
        |done| *done,
    );
    assert!(count(&daemon, LEARNING) > 0, "the ON report fed learning");

    // A long job, sampled while ON.
    let mut command = daemon.arcctl_command(&["exec", "--", "cargo", "test"]);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut long = child_watchdog::Owned::spawn(&mut command).unwrap();
    let wrapper = long.child.id();
    let job = eventually(
        "the long job RUNNING",
        || {
            daemon
                .rows("SELECT id FROM jobs WHERE state='RUNNING'")
                .first()
                .and_then(|row| row["id"].as_str().map(str::to_owned))
        },
        Option::is_some,
    )
    .unwrap();
    eventually(
        "process-tree samples of the RUNNING job while ON",
        || samples(&daemon, &job),
        |n| *n > 0,
    );

    // OFF: exactly one policy.changed row; the read reports paused, with
    // the commit time, never zero usage.
    set(&daemon, false);
    assert_eq!(daemon.policy_changes("meter.enabled").len(), 1);
    let paused = daemon.json(&["meter", "measurement"]);
    let committed = scalar(
        &daemon,
        "SELECT updated_at AS t FROM policy_states WHERE key='meter.enabled'",
    );
    assert_eq!(paused["enabled"], false, "{paused}");
    assert_eq!(paused["paused_since_ms"], committed, "{paused}");
    let (kept_samples, kept_tree) = (samples(&daemon, &job), tree(&daemon, &job));
    let all_samples = count(&daemon, "SELECT count(*) AS n FROM resource_samples");

    // Pressure sampling continues (asserted in `sequence`), and no job
    // reading is written over two more publications.
    two_more_samples(&daemon);
    assert_eq!(samples(&daemon, &job), kept_samples, "no new reading");
    assert_eq!(tree(&daemon, &job), kept_tree, "no new tree reading");
    // S4: the running job was never signalled; recorded data is kept.
    assert!(has_child(wrapper), "the long job is still running");
    assert!(reported(&daemon, &control), "the ON report is kept");
    assert_eq!(
        count(&daemon, "SELECT count(*) AS n FROM resource_samples"),
        all_samples,
        "recorded samples are kept"
    );

    // ON resumes recording on the next sample, and the measurement read
    // says measuring again.
    set(&daemon, true);
    assert_eq!(daemon.policy_changes("meter.enabled").len(), 2);
    assert_eq!(
        daemon.json(&["meter", "measurement"]),
        serde_json::json!({"schema_version": 1, "enabled": true, "paused_since_ms": null})
    );
    eventually(
        "a new reading after ON",
        || samples(&daemon, &job),
        |n| *n > kept_samples,
    );

    // OFF again, then the job ends: its exit status is unchanged and its
    // terminal Meter report and learning samples are not recorded.
    set(&daemon, false);
    assert_eq!(daemon.policy_changes("meter.enabled").len(), 3);
    let learning = count(&daemon, LEARNING);
    let resumed = samples(&daemon, &job);
    assert!(has_child(wrapper), "OFF again does not signal the job");
    drop(long.child.stdin.take());
    let exit = long.wait("arcctl exec cargo test").unwrap();
    assert!(exit.success(), "the long job exits normally: {exit:?}");
    // `arcctl exec` delivers its terminal report before it exits.
    assert!(!reported(&daemon, &job), "no Meter report while OFF");
    assert_eq!(samples(&daemon, &job), resumed, "no reading while OFF");
    assert_eq!(count(&daemon, LEARNING), learning, "no learning sample");
}

/// 72 h + 1 h before now, as the 19-digit decimal nanoseconds the Meter
/// stores.
fn old_ns(offset_ms: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    format!("{:019}", (now - 73 * 3_600_000 + offset_ms) * 1_000_000)
}

fn ticks(daemon: &PolicyDaemon) -> usize {
    std::fs::read_to_string(daemon.fixture.root.join("ticks"))
        .map(|text| text.lines().count())
        .unwrap_or(0)
}

fn two_more_passes(daemon: &PolicyDaemon) {
    let start = ticks(daemon);
    eventually(
        "two more retention passes",
        || ticks(daemon),
        |n| *n >= start + 2,
    );
}

#[test]
fn meter_enabled_off_pauses_usage_rollups_and_keeps_raw_rows_then_on_rolls_them_up() {
    let _serial = coordination::serial();
    let ticks_file = PolicyDaemon::prepare(Mode::Production);
    let tick_path = ticks_file.fixture.root.join("ticks");
    let daemon = ticks_file
        .with_env("ARC_RETENTION_INTERVAL_MS", "50")
        .with_env("ARC_SWEEP_TICK_FILE", tick_path)
        .start();
    set(&daemon, false);
    // Two raw samples of one process, past the 72 h raw retention.
    daemon.execute(&format!(
        "INSERT INTO resource_samples(timestamp_ns,process_identity,cpu_time_ns,rss_bytes,
           disk_write_bytes,attribution_confidence)
         VALUES('{}','{{\"pid\":7}}','1000000000',4096,10,'A'),
               ('{}','{{\"pid\":7}}','3000000000',8192,30,'A')",
        old_ns(0),
        old_ns(1_000)
    ));
    let raw = "SELECT count(*) AS n FROM resource_samples";
    let rollups = "SELECT count(*) AS n FROM resource_rollups";
    two_more_passes(&daemon);
    assert_eq!(count(&daemon, raw), 2, "raw rows are kept while OFF");
    assert_eq!(count(&daemon, rollups), 0, "no rollup while OFF");

    // Positive control: ON, the next passes roll them up.
    set(&daemon, true);
    eventually(
        "the raw rows rolled up after ON",
        || (count(&daemon, raw), count(&daemon, rollups)),
        |(raw, rollups)| *raw == 0 && *rollups > 0,
    );
}
