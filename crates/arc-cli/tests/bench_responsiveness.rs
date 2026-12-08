//! Phase 4 closeout Lane A: proxy responsiveness (MET-029 item 1) and the
//! ARC ON/OFF comparison on a proxy workload (G-04 item 1) through built
//! `arcctl bench responsiveness`, a real daemon and an offline fixture
//! workload. Contract: `.arc-verify/phase-4-closeout/contract.md`.
//!
//! The workload is a `cargo` stub on the fixture PATH that runs the offline
//! `arc-load-fixture` for a fixed amount of CPU time, then exits 0 for
//! `cargo test` and 3 for `cargo build`. OFF runs it directly; ON runs it
//! through built `arcctl exec` and the daemon. The probe's interval and
//! sample count come only from the explicit `ARC_BENCH_TUNING_FILE`.
//! Correctness never depends on elapsed time: every assertion is a count,
//! an exit code, a stored row or a finite non-negative value, and no test
//! states that either arm is faster or bounds a measured value.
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
use std::process::Output;

/// The probe's explicit test configuration.
const INTERVAL_MS: u64 = 2;
const SAMPLES: u64 = 25;

/// An offline workload: one line per start, known bytes on each stream, exit 17.
const WORKLOAD: &str = "#!/bin/sh
echo start >> \"$HOME/starts\"
printf 'workload-stdout'
printf 'workload-stderr' >&2
exit 17
";

#[test]
fn seam_schema_21_and_the_on_arm_route_runs_a_workload_once_with_its_exit_code() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let applied = daemon.rows(
        "SELECT (SELECT count(*) FROM schema_migrations WHERE id='0021_responsiveness') AS applied,
         (SELECT count(*) FROM pragma_table_info('responsiveness_samples')) AS columns",
    );
    assert_eq!(applied[0], json!({"applied": 1, "columns": 7}));
    daemon.stub("cargo", WORKLOAD);
    let output = daemon.arcctl(&["exec", "--", "cargo", "test"]);
    assert_eq!(output.status.code(), Some(17), "{output:?}");
    assert_eq!(output.stdout, b"workload-stdout");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("workload-stderr"),
        "{output:?}"
    );
    let starts = std::fs::read_to_string(daemon.home.join("starts")).unwrap();
    assert_eq!(starts, "start\n");
}

/// A `cargo` stub that records each start and burns a fixed 30 ms of CPU.
fn burning_cargo(daemon: &PolicyDaemon) {
    let load = env!("CARGO_BIN_EXE_arc-load-fixture");
    daemon.stub(
        "cargo",
        &format!(
            "#!/bin/sh\necho \"$1\" >> \"$HOME/starts\"\n'{load}' 0 30 >/dev/null || exit 9\n\
             case \"$1\" in test) exit 0 ;; *) exit 3 ;; esac\n"
        ),
    );
}

fn bench(daemon: &PolicyDaemon, args: &[&str]) -> Output {
    let tuning = daemon.fixture.root.join("bench-tuning.json");
    std::fs::write(
        &tuning,
        json!({"probe_interval_ms": INTERVAL_MS, "probe_samples": SAMPLES}).to_string(),
    )
    .unwrap();
    let mut all = vec!["bench", "responsiveness"];
    all.extend_from_slice(args);
    let mut command = daemon.arcctl_command(&all);
    command.env("ARC_BENCH_TUNING_FILE", &tuning);
    child_watchdog::output(&mut command, &format!("arcctl {}", all.join(" "))).unwrap()
}

/// Every stored switch row (`governor.enabled`, the SRS 15.5 keys and the
/// plugin switches) and the `policy.changed` rows written for those keys.
fn switches(daemon: &PolicyDaemon) -> (Vec<Value>, Vec<Value>) {
    use arc_ipc::governor::GovernorSwitchKey as K;
    let keys: Vec<String> = [K::GovernorEnabled]
        .into_iter()
        .chain(K::SWEEP)
        .chain(K::POLICY)
        .chain(K::NOTIFICATIONS)
        .chain(K::DIAGNOSTICS)
        .chain(K::CATALOGUE)
        .map(|key| format!("'{}'", key.as_str()))
        .collect();
    let keys = keys.join(",");
    let rows = daemon.rows(&format!(
        "SELECT key, enabled, policy_revision FROM policy_states
         WHERE key IN ({keys}) OR key LIKE 'plugins.%' ORDER BY key"
    ));
    let changed = daemon.rows(&format!(
        "SELECT entity_id, payload_redacted_json FROM audit_events
         WHERE event_type='policy.changed' AND (entity_id IN ({keys}) OR entity_id LIKE 'plugins.%')
         ORDER BY rowid"
    ));
    (rows, changed)
}

/// Every `policy.changed` row, in order.
fn policy_changed(daemon: &PolicyDaemon) -> Vec<Value> {
    daemon.rows(
        "SELECT entity_id, json_extract(payload_redacted_json,'$.reason') AS reason
         FROM audit_events WHERE event_type='policy.changed' ORDER BY rowid",
    )
}

fn count(daemon: &PolicyDaemon, sql: &str) -> u64 {
    daemon.rows(&format!("SELECT ({sql}) AS n"))[0]["n"]
        .as_u64()
        .unwrap()
}

fn finite_ms(value: &Value) -> f64 {
    let ms = value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"));
    assert!(ms.is_finite() && ms >= 0.0, "{ms}");
    ms
}

/// Run the bench with `--json` and check what holds for both arms of any
/// workload: shape, label, exact runs and samples, the typed read, the
/// stored rows and the per-arm audit rows.
fn run_and_check(daemon: &PolicyDaemon, runs: u64, subcommand: &str) -> Value {
    let output = bench(
        daemon,
        &[
            "--runs",
            &runs.to_string(),
            "--json",
            "--",
            "cargo",
            subcommand,
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1, "{report}");
    assert_eq!(report["kind"], "arcctl.bench.responsiveness");
    assert_eq!(
        report["label"],
        "proxy measurement on this host; not a performance claim"
    );
    assert_eq!(report["metric"], "interactive.response.latency_ms");
    assert_eq!(
        report["probe"],
        json!({"interval_ms": INTERVAL_MS, "samples_per_arm": SAMPLES})
    );
    let text = report.to_string();
    for claim in ["improve", "faster", "speedup", "better"] {
        assert!(!text.contains(claim), "{claim} in {text}");
    }
    let run_id = report["run_id"].as_str().unwrap().to_owned();
    let arms = report["arms"].as_array().unwrap();
    assert_eq!(arms.len(), 2, "{report}");
    for (arm, name, route) in [(&arms[0], "off", "direct"), (&arms[1], "on", "arcctl exec")] {
        assert_eq!((&arm["arm"], &arm["route"]), (&json!(name), &json!(route)));
        assert_eq!(arm["runs"], runs, "{arm}");
        assert_eq!(arm["exit_codes"].as_array().unwrap().len() as u64, runs);
        finite_ms(&arm["cpu_core_seconds"]);
        assert!(arm["wall_ms"].is_u64(), "{arm}");
        let latency = &arm["latency"];
        assert_eq!(latency["sample_count"], SAMPLES, "{arm}");
        assert_eq!(arm["recorded_samples"], SAMPLES, "{arm}");
        let (p50, p95) = (finite_ms(&latency["p50_ms"]), finite_ms(&latency["p95_ms"]));
        assert!(p50 <= p95, "{latency}");
        // The typed daemon read serves the same stored samples.
        let read = daemon.json(&["metrics", "responsiveness", "--run", &run_id, "--arm", name]);
        assert_eq!(
            read,
            json!({"schema_version": 1, "metric": "interactive.response.latency_ms",
                   "run_id": run_id, "arm": name, "sample_count": SAMPLES,
                   "p50_ms": latency["p50_ms"], "p95_ms": latency["p95_ms"]})
        );
        let stored = daemon.rows(&format!(
            "SELECT count(*) AS n, min(sample_index) AS first, max(sample_index) AS last,
                    sum(latency_ms >= 0) AS non_negative
             FROM responsiveness_samples WHERE run_id='{run_id}' AND arm='{name}'"
        ));
        assert_eq!(
            stored[0],
            json!({"n": SAMPLES, "first": 0, "last": SAMPLES - 1, "non_negative": SAMPLES})
        );
        let audit = daemon.rows(&format!(
            "SELECT json_extract(payload_redacted_json,'$.completed') AS completed,
                    json_extract(payload_redacted_json,'$.exit_codes') AS exit_codes,
                    json_extract(payload_redacted_json,'$.sample_count') AS samples
             FROM audit_events WHERE event_type='meter.responsiveness.arm'
             AND entity_id='{run_id}' AND json_extract(payload_redacted_json,'$.arm')='{name}'"
        ));
        assert_eq!(audit.len(), 1, "{audit:?}");
        assert_eq!(audit[0]["completed"], arm["completed"]);
        assert_eq!(audit[0]["exit_codes"], arm["exit_codes"].to_string());
        assert_eq!(audit[0]["samples"], SAMPLES);
    }
    // Both arms ran the same workload the same number of times.
    assert_eq!(arms[0]["exit_codes"], arms[1]["exit_codes"], "{report}");
    let starts = std::fs::read_to_string(daemon.home.join("starts")).unwrap();
    assert_eq!(starts, format!("{subcommand}\n").repeat(2 * runs as usize));
    std::fs::remove_file(daemon.home.join("starts")).unwrap();
    report
}

/// MET-029 item 1 and G-04 item 1: both arms complete every run, report the
/// same exit codes and record exactly the configured latency samples in ms;
/// only the ON arm is admitted by the daemon, and no stored switch or
/// `policy.changed` row changes.
#[test]
fn bench_on_off_reports_exact_completions_and_records_latency_samples_in_ms() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    burning_cargo(&daemon);
    // A non-default stored switch, so "unchanged" covers a written row.
    // With learning OFF no admitted job writes a learned-estimate row, so
    // the whole `policy.changed` count must stay exactly the same.
    let set = daemon.json(&["switch", "set", "learning.enabled", "off"]);
    assert_eq!(set["switch"]["enabled"], false, "{set}");
    let before = switches(&daemon);
    let changed = policy_changed(&daemon);
    assert_eq!(changed.len(), 1, "{changed:?}");
    let jobs = count(&daemon, "SELECT count(*) FROM jobs");
    let report = run_and_check(&daemon, 3, "test");
    for arm in report["arms"].as_array().unwrap() {
        assert_eq!(arm["completed"], 3, "{arm}");
        assert_eq!(arm["exit_codes"], json!([0, 0, 0]), "{arm}");
    }
    assert_eq!(count(&daemon, "SELECT count(*) FROM jobs") - jobs, 3);
    assert_eq!(switches(&daemon), before);
    assert_eq!(policy_changed(&daemon), changed);
    assert_eq!(
        daemon.json(&["switch", "get", "learning.enabled"])["enabled"],
        false
    );
}

/// G-04 item 1, SRS 18.1: a failing workload is counted and reported with
/// its exit code in both arms; nothing is dropped or retried. With every
/// switch at its default (learning ON), no switch row or switch
/// `policy.changed` row changes; the only new `policy.changed` rows are the
/// daemon's own learned estimates for the jobs the ON arm ran through ARC.
#[test]
fn bench_reports_a_failing_workload_with_the_same_exit_codes_in_both_arms() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    burning_cargo(&daemon);
    let before = switches(&daemon);
    let changed = policy_changed(&daemon);
    let report = run_and_check(&daemon, 2, "build");
    for arm in report["arms"].as_array().unwrap() {
        assert_eq!(arm["completed"], 0, "{arm}");
        assert_eq!(arm["exit_codes"], json!([3, 3]), "{arm}");
    }
    assert_eq!(switches(&daemon), before);
    let after = policy_changed(&daemon);
    assert_eq!(after[..changed.len()], changed[..]);
    for row in &after[changed.len()..] {
        assert_eq!(
            row,
            &json!({"entity_id": "policy.learning", "reason": "learned_estimate"})
        );
    }
    let text = bench(&daemon, &["--runs", "1", "--", "cargo", "build"]);
    assert!(text.status.success(), "{text:?}");
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("not a performance claim"), "{text}");
    assert!(text.contains("0 of 1"), "{text}");
}

/// An older daemon (no `meter.responsiveness.v1` advertisement) gets a clear
/// unsupported result naming the missing operation; no workload starts and
/// nothing is stored.
#[test]
fn an_older_daemon_without_the_capability_gets_a_clear_unsupported_result() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    burning_cargo(&daemon);
    let socket = &daemon.fixture.socket;
    std::fs::remove_file(socket.parent().unwrap().join(".meter-responsiveness-v1")).unwrap();
    let output = bench(&daemon, &["--runs", "2", "--json", "--", "cargo", "test"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    for part in [
        "UNSUPPORTED_CAPABILITY",
        "meter.responsiveness.record",
        "Update and restart the ARC daemon",
    ] {
        assert!(stderr.contains(part), "{part}: {stderr}");
    }
    assert!(!daemon.home.join("starts").exists());
    let read = daemon.arcctl(&["metrics", "responsiveness", "--run", "r-1", "--arm", "off"]);
    assert_eq!(read.status.code(), Some(1), "{read:?}");
    let stderr = String::from_utf8_lossy(&read.stderr);
    assert!(stderr.contains("meter.responsiveness ("), "{stderr}");
    assert_eq!(
        count(&daemon, "SELECT count(*) FROM responsiveness_samples"),
        0
    );
}
