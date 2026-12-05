//! Phase 4 learning-and-foreground Lane C (task-2c): completed jobs per CPU
//! core-hour (MTR-017), the Estimated savings (MTR-016 item 1) and the
//! before/after learning metrics (POL-013 item 1), through built `arcctl`
//! and a real daemon over seeded recorded rows. The learning activation is
//! the real `learning.enabled` change made through `arcctl switch set`.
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

use policy_daemon::{Mode, PolicyDaemon};
use serde_json::{json, Value};

const HOUR_MS: u64 = 3_600_000;
const END_MS: u64 = 1_780_000_000_123;

/// Contract seam: `meter.trend` is still served beside the new reads;
/// `arcctl meter core-hours` echoes the frozen `meter.trend` window of its
/// range, and `arcctl meter learning-effect` returns the five before/after
/// metrics in order and an estimate labelled `Estimated`.
#[test]
fn seam_meter_reads_answer_within_the_frozen_contract() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let end = END_MS.to_string();
    let trend: Value = daemon.json(&["meter", "trend", "--range", "day", "--end-ms", &end]);
    let stop = END_MS.div_ceil(HOUR_MS) * HOUR_MS;
    assert_eq!(trend["end_ms"], stop, "{trend}");
    let hours: Value = daemon.json(&["meter", "core-hours", "--range", "day", "--end-ms", &end]);
    assert_eq!(hours["schema_version"], 1, "{hours}");
    assert_eq!(hours["query"]["range"], "day");
    assert_eq!(hours["start_ms"], trend["start_ms"]);
    assert_eq!(hours["end_ms"], trend["end_ms"]);
    let effect: Value = daemon.json(&["meter", "learning-effect"]);
    let metrics: Vec<&str> = effect["before_after"]["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["metric"].as_str().unwrap())
        .collect();
    assert_eq!(
        metrics,
        [
            "prediction_error_percent",
            "jobs_per_core_hour",
            "pressure_events",
            "swap_events",
            "queue_wait_ms"
        ],
        "{effect}"
    );
    assert_eq!(effect["savings_estimate"]["label"], "Estimated");
}

const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * HOUR_MS;
const GIB: u64 = 1 << 30;

/// `(n, class, state, finished_at, report)` of [`seed_job`].
type SeededJob<'a> = (u32, &'a str, &'a str, u64, Option<(&'a str, &'a str)>);

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn id(n: u32) -> String {
    format!("{n:032x}")
}

/// A finished job (fixture seeding only): its state, class and, when `cpu`
/// is set, its stored job Meter report (`relation`, waited CPU total as
/// JSON text), and an admitted root Traffic entry that waited `wait_ms`.
fn seed_job(
    daemon: &PolicyDaemon,
    n: u32,
    (class, state): (&str, &str),
    finished_at: u64,
    report: Option<(&str, &str)>,
    wait_ms: Option<u64>,
) {
    let job = id(n);
    let mut sql = format!(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,finished_at)
         VALUES('{job}','{class}','HOST_LOCAL','SCHEDULED','{state}',{finished_at},{finished_at});"
    );
    if let Some((relation, cpu)) = report {
        let root = if relation == "canonical_root" {
            job.clone()
        } else {
            id(1)
        };
        sql += &format!(
            "INSERT INTO job_meter_summaries(job_id,measurement_aware,relation,root_job_id,
               terminal_at_ms,report_id,report_json) VALUES('{job}',1,'{relation}','{root}',
               {finished_at},'{job}','{{\"cpu_core_seconds\":{{\"total\":{cpu}}}}}');"
        );
    }
    if let Some(wait) = wait_ms {
        sql += &format!(
            "INSERT INTO traffic_entries(job_id,state,queued_at_ms,granted_at_ms,generation,context)
             VALUES('{job}','COMPLETED',{},{finished_at},1,'{n:064x}');",
            finished_at - wait
        );
    }
    daemon.execute(&sql);
}

/// MTR-017 item 1: `arcctl meter core-hours --json` counts the completed
/// local jobs of the frozen window and divides the measured ones by their
/// waited CPU core-hours exactly: 3 measured jobs over 7200 core-seconds is
/// 1.5 jobs per core-hour. Nested, unmeasured, remote, outside-window and
/// not-completed jobs never add CPU. A window whose measured CPU is zero is
/// `null` jobs per core-hour, and a window without a measured job has
/// `null` core-hours ("no data"), never infinity or 0.
#[test]
fn mtr_017_arcctl_core_hours_json_is_exact_on_seeded_completions_and_null_without_core_hours() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let now = now_ms();
    let inside = now - 2 * HOUR_MS;
    let rows: [SeededJob; 9] = [
        (
            1,
            "BUILD",
            "SUCCEEDED",
            inside,
            Some(("canonical_root", "1800")),
        ),
        (
            2,
            "TEST",
            "FAILED",
            inside,
            Some(("canonical_root", "3600.0")),
        ),
        (
            3,
            "LINT",
            "SIGNALED",
            inside,
            Some(("canonical_root", "1800")),
        ),
        (
            4,
            "BUILD",
            "SUCCEEDED",
            inside,
            Some(("included_in_root", "999")),
        ),
        (
            5,
            "BUILD",
            "SUCCEEDED",
            inside,
            Some(("canonical_root", "null")),
        ),
        (
            6,
            "REMOTE_EXEC",
            "SUCCEEDED",
            inside,
            Some(("canonical_root", "99")),
        ),
        (
            7,
            "BUILD",
            "SUCCEEDED",
            now - 25 * HOUR_MS,
            Some(("canonical_root", "99")),
        ),
        (8, "BUILD", "SPAWN_FAILED", inside, None),
        (9, "BUILD", "OUTCOME_UNKNOWN", inside, None),
    ];
    for (n, class, state, at, report) in rows {
        seed_job(&daemon, n, (class, state), at, report, None);
    }
    let end = now.to_string();
    let reply = daemon.json(&["meter", "core-hours", "--range", "day", "--end-ms", &end]);
    let stop = now.div_ceil(HOUR_MS) * HOUR_MS;
    assert_eq!(
        (reply["start_ms"].as_u64(), reply["end_ms"].as_u64()),
        (Some(stop - DAY_MS), Some(stop)),
        "{reply}"
    );
    assert_eq!(reply["completed_jobs"], 5, "{reply}");
    assert_eq!(reply["measured_jobs"], 3);
    assert_eq!(reply["cpu_core_hours"].as_f64(), Some(2.0));
    assert_eq!(reply["jobs_per_core_hour"].as_f64(), Some(1.5));

    // Zero measured CPU five days ago: zero core-hours, no ratio.
    let zero_at = now - 5 * DAY_MS;
    seed_job(
        &daemon,
        10,
        ("BUILD", "SUCCEEDED"),
        zero_at - 10 * MINUTE_MS,
        Some(("canonical_root", "0")),
        None,
    );
    let zero = daemon.json(&[
        "meter",
        "core-hours",
        "--range",
        "hour",
        "--end-ms",
        &zero_at.to_string(),
    ]);
    assert_eq!(
        (
            zero["completed_jobs"].as_u64(),
            zero["measured_jobs"].as_u64()
        ),
        (Some(1), Some(1)),
        "{zero}"
    );
    assert_eq!(zero["cpu_core_hours"].as_f64(), Some(0.0));
    assert_eq!(zero["jobs_per_core_hour"], Value::Null);
    let empty_end = (now - 10 * DAY_MS).to_string();
    let empty = daemon.json(&[
        "meter",
        "core-hours",
        "--range",
        "hour",
        "--end-ms",
        &empty_end,
    ]);
    assert_eq!(
        (
            &empty["completed_jobs"],
            &empty["cpu_core_hours"],
            &empty["jobs_per_core_hour"]
        ),
        (&json!(0), &Value::Null, &Value::Null),
        "{empty}"
    );
}

/// POL-013 item 1 and MTR-016 item 1 through `arcctl meter learning-effect
/// --json`. Learning is switched OFF and back ON with `arcctl switch set`;
/// the reply splits at that recorded activation and reports the five
/// recorded metrics before and after it with their sample counts, "no
/// data" (`null`) where nothing was recorded. The savings estimate is
/// labelled Estimated with its basis (learned samples, confidence, policy
/// version, inputs) and compares the static L0 reservation with the learned
/// one from the recorded admission decisions. Memory pressure comes only
/// from the injected Normal source, so the host adds no pressure event.
#[test]
fn pol_013_mtr_016_arcctl_learning_effect_splits_at_the_activation_and_labels_the_estimate() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Pressure).start();
    const KEY: &str = "learning.enabled";
    let off: Value = daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(off["switch"]["enabled"], false, "{off}");
    let on: Value = daemon.json(&["switch", "set", KEY, "on"]);
    assert_eq!(on["switch"]["enabled"], true, "{on}");
    let activation = daemon.rows(
        "SELECT created_at AS at FROM audit_events WHERE event_type='policy.changed'
         AND entity_id='learning.enabled' ORDER BY rowid DESC LIMIT 1",
    )[0]["at"]
        .as_u64()
        .unwrap();
    let before = activation - 30 * MINUTE_MS;
    let after = activation;
    // Before: 2 jobs of 1 core-hour each, waits 1000 and 3000 ms,
    // prediction errors 10 and -30 %, 2 memory pressure events.
    seed_job(
        &daemon,
        1,
        ("BUILD", "SUCCEEDED"),
        before,
        Some(("canonical_root", "3600")),
        Some(1000),
    );
    seed_job(
        &daemon,
        2,
        ("TEST", "SUCCEEDED"),
        before + 1,
        Some(("canonical_root", "3600")),
        Some(3000),
    );
    // After: 1 job of 0.5 core-hours, wait 500 ms, errors 5, -5 and 2 %,
    // 2 swap observations of which one grew.
    seed_job(
        &daemon,
        3,
        ("BUILD", "SUCCEEDED"),
        after,
        Some(("canonical_root", "1800")),
        Some(500),
    );
    let signature = "BUILD|CARGO|-|macos-aarch64";
    let mut sql = String::new();
    for (n, at, percent) in [
        (1, before, 10.0),
        (2, before + 1, -30.0),
        (3, after, 5.0),
        (4, after + 1, -5.0),
        (5, after + 2, 2.0),
    ] {
        sql += &format!(
            "INSERT INTO policy_prediction_errors(job_id,signature_key,basis,rss_error_percent,
               policy_version,recorded_at_ms) VALUES('{}','{signature}','learned',{percent},
               'arc-l1-learning-v1',{at});",
            id(n)
        );
    }
    for (n, level) in [(0, "warning"), (1, "critical")] {
        sql += &format!(
            "INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,
               created_at) VALUES('seeded-pressure-{n}','WARN','resource.pressure','memory',
               '{{\"resource\":\"memory\",\"level\":\"{level}\",\"source\":\"meter\"}}',{});",
            before + n
        );
    }
    for (n, max) in [(3, 900), (4, 100)] {
        sql += &format!(
            "INSERT INTO policy_job_observations(job_id,signature_key,samples,
               first_swap_used_bytes,max_swap_used_bytes,max_pressure,max_overlap,updated_at_ms)
             VALUES('{}','{signature}',2,100,{max},'normal',1,{after});",
            id(n)
        );
    }
    // The learned statistics and two learned admission decisions: static L0
    // reservations of 4 GiB / 2000 millicores, learned 2 and 3 GiB / 1000
    // and 1500 millicores.
    sql += &format!(
        "INSERT INTO policy_learning_stats(signature_key,job_class,tool_family,os_arch,
           sample_count,rss_histogram_json,confidence,policy_version,updated_at_ms)
         VALUES('{signature}','BUILD','CARGO','macos-aarch64',8,'[]',0.75,'arc-l1-learning-v1',{after});"
    );
    for (n, memory, cpu) in [(1, 2 * GIB, 1000), (3, 3 * GIB, 1500)] {
        let evidence = json!({
            "policy_version": "arc-l1-learning-v1", "signature": signature,
            "sample_count": 8, "confidence_permille": 750,
            "estimate_memory_bytes": memory, "p95_memory_bytes": memory,
            "estimate_cpu_millis": cpu,
            "reservation_memory_before_bytes": 4 * GIB, "reservation_memory_after_bytes": memory,
            "reservation_cpu_before_millis": 2000, "reservation_cpu_after_millis": cpu,
            "window_before": null, "window_after": null,
            "fallback_reason": null, "pressure": "normal"
        });
        sql += &format!(
            "INSERT INTO policy_decisions(id,job_id,policy_version,decision,reason_code,created_at,
               recorded_at_ms,learned_evidence_json) VALUES('seeded-decision-{n}','{}',
               'policy-v1','admit','learned_estimate',{after},{after},'{evidence}');",
            id(n)
        );
    }
    daemon.execute(&sql);

    let reply = daemon.json(&["meter", "learning-effect"]);
    let ba = &reply["before_after"];
    assert_eq!(
        ba["split"],
        json!({"kind": "activation", "at_ms": activation, "policy_version_id": null}),
        "{reply}"
    );
    let cell = |value: Option<f64>, n: u64| json!({"value": value, "sample_count": n});
    let expected = [
        (
            "prediction_error_percent",
            cell(Some(20.0), 2),
            cell(Some(4.0), 3),
        ),
        ("jobs_per_core_hour", cell(Some(1.0), 2), cell(Some(2.0), 1)),
        ("pressure_events", cell(Some(2.0), 2), cell(None, 0)),
        ("swap_events", cell(None, 0), cell(Some(1.0), 2)),
        ("queue_wait_ms", cell(Some(2000.0), 2), cell(Some(500.0), 1)),
    ];
    let metrics = ba["metrics"].as_array().unwrap();
    assert_eq!(metrics.len(), expected.len(), "{reply}");
    for (row, (metric, before, after)) in metrics.iter().zip(expected) {
        assert_eq!(row["metric"], metric, "{reply}");
        assert_eq!(row["before"], before, "{metric}: {reply}");
        assert_eq!(row["after"], after, "{metric}: {reply}");
    }
    let estimate = &reply["savings_estimate"];
    assert_eq!(estimate["label"], "Estimated", "{reply}");
    assert_eq!(estimate["unavailable_reason"], Value::Null);
    assert_eq!(
        (
            &estimate["sample_count"],
            &estimate["confidence_permille"],
            &estimate["policy_version"]
        ),
        (&json!(8), &json!(750), &json!("arc-l1-learning-v1"))
    );
    assert_eq!(
        estimate["inputs"],
        json!({"learned_signatures": 1, "recorded_decisions": 2,
            "static_policy": "macos-memory-l0-v1",
            "window_start_ms": after, "window_end_ms": after})
    );
    assert_eq!(
        estimate["values"],
        json!([
            {"quantity": "reserved_memory_bytes", "static_l0": (4 * GIB) as f64,
                "learned": (5 * GIB / 2) as f64},
            {"quantity": "reserved_cpu_millis", "static_l0": 2000.0, "learned": 1250.0}
        ])
    );
    // Never a measured saving: no measured fields, no SavingsReport shape.
    assert!(estimate.get("reclaimed_bytes").is_none() && estimate.get("estimate").is_none());
}
