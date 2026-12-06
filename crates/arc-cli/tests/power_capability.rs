//! Phase 5 Lane C: the native power/thermal learning input (NFR-028; SRS
//! L2452, §11.6) and the resource-control capability read (ADR-012; SRS §6
//! L582-L586, §18.2 L2468-L2472) through built `arcctl` and a real daemon.
//! Contract: `.arc-verify/phase-5-install-release/contract.md`.
//!
//! The production `arc-daemon` serves the capability read and its native
//! power sample. Learning targets use `arc-pressure-daemon-fixture`, whose
//! only injected input here is the power sample (`ARC_POWER_CONTROL`;
//! memory pressure Normal, swap and disk I/O 0 as in every Phase 4 target);
//! every job, permit, window, exploration and decision is production code
//! and is read from the recorded rows.
//!
//! Every process gets a cleared environment, a temporary HOME, an explicit
//! PATH and explicit socket, database and tuning paths, and LLVM_PROFILE_FILE
//! through the shared instrumentation helper (`fixtures/policy_daemon.rs`).
//! The daemon is stopped and the fixture removed on drop. Waits poll
//! observed state with a 60 s diagnostic watchdog.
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
#[path = "power_capability/rig.rs"]
mod rig;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use policy_daemon::{Mode, PolicyDaemon};
use rig::Rig;
use serde_json::{json, Value};

const BATTERY: &str = "battery 40 off nominal";
const THERMAL: &str = "ac 100 off serious";
const AC: &str = "ac 100 off nominal";

/// Seam: the injected-sample daemon starts and serves the existing liveness
/// read, and `arcctl daemon status` is the same report as `arcctl status`.
#[test]
fn seam_pressure_daemon_serves_status_and_daemon_status_is_its_alias() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Pressure).start();
    let status = daemon.arcctl(&["status"]);
    assert!(status.status.success(), "{status:?}");
    let line = String::from_utf8(status.stdout).unwrap();
    assert!(line.starts_with("running. Socket: "), "{line}");
    assert!(line.contains(". Protocol: 1. "), "{line}");
    let alias = daemon.arcctl(&["daemon", "status"]);
    assert!(alias.status.success(), "{alias:?}");
    assert_eq!(String::from_utf8(alias.stdout).unwrap(), line);
}

/// ADR-012 on macOS: `arcctl status --json` and `arcctl daemon status
/// --json` carry the production daemon's capability read: no hard RAM or
/// hard process-group limit, process-group control partial, admission and
/// priority control supported; never a percentage. The same daemon's Meter
/// serves its native power sample (NFR-028 items 1-3).
#[test]
fn adr_012_status_json_advertises_macos_resource_controls_and_the_native_power_sample() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let status = daemon.json(&["status"]);
    let alias = daemon.json(&["daemon", "status"]);
    assert_eq!(status, alias);
    assert_eq!(status["daemon"], "running", "{status}");
    let expected = if cfg!(target_os = "macos") {
        json!({"schema_version": 1, "platform": "macos", "resource_control": {
            "hard_ram_limit": "unsupported", "hard_process_group_limit": "unsupported",
            "process_group_control": "partial", "admission_priority_control": "supported"}})
    } else {
        status["resource_control"].clone()
    };
    assert_eq!(status["resource_control"], expected, "{status}");
    for (name, state) in status["resource_control"]["resource_control"]
        .as_object()
        .unwrap()
    {
        assert!(
            ["supported", "partial", "unsupported"].contains(&state.as_str().unwrap()),
            "{name}: {state}"
        );
        if name.starts_with("hard_") {
            assert_eq!(state, "unsupported", "{name} is never advertised");
        }
    }
    let power = daemon.json(&["meter", "power"]);
    assert_eq!(power["schema_version"], 1, "{power}");
    assert!(power["sampled_at_ms"].as_u64().is_some_and(|ms| ms > 0));
    // A level only accompanies a known source; no battery is absent, not 0.
    if let Some(percent) = power.get("battery_percent") {
        assert!(percent.as_u64().is_some_and(|p| p <= 100), "{power}");
        assert_ne!(power["source"], "unsupported", "{power}");
    }
    if cfg!(target_os = "macos") {
        assert!(
            power["source"] == "ac" || power["source"] == "battery",
            "{power}"
        );
        assert_ne!(power["thermal_pressure"], "unsupported", "{power}");
        // NFR-028 item 2: the daemon served the documented OS read of Low
        // Power Mode (on or off), not a placeholder.
        assert_ne!(power["low_power_mode"], "unsupported", "{power}");
        assert!(power["low_power_mode"].is_string(), "{power}");
    }
}

/// NFR-028 items 4: a battery sample and then a serious thermal sample each
/// hold the Test window's growth (one clean confident run would grow it),
/// pause an otherwise eligible exploration with the power reason, and
/// record `power_reason` on every decision and on the window row.
#[test]
fn nfr_028_battery_and_thermal_samples_hold_growth_pause_exploration_and_record_the_reason() {
    let _serial = coordination::serial();
    let rig = Rig::start(BATTERY);
    let held = |job: &Value, reason: &str| {
        let decisions = rig.decisions(job);
        assert!(!decisions.is_empty(), "{job}");
        assert!(
            decisions.iter().all(|d| d["power_reason"] == reason),
            "{decisions:?}"
        );
        assert!(
            decisions.iter().all(|d| d["reason"] != "window_grown"),
            "{decisions:?}"
        );
    };
    // Battery: a clean, confident run does not grow the window.
    let first = rig.train();
    held(&first, "on_battery");
    assert_eq!(
        rig.window(),
        json!({"window": 1, "last_reason": null, "power_reason": "on_battery"})
    );
    // Battery: the next job is eligible (confidence 1.0, budget 2, Normal
    // pressure, rested) and its exploration pauses.
    let launch = rig.launch();
    let second = rig.sampled(&launch);
    assert_eq!(
        rig.exploration(&second),
        Some(
            json!({"outcome": "refused", "refused_reason": "on_battery", "base": 1,
                    "chosen": null, "budget_before": 2, "budget_after": 2})
        )
    );
    rig.complete(launch, &second);
    held(&second, "on_battery");
    assert_eq!(rig.window()["window"], 1);
    // Serious thermal pressure on AC: the same hold with its own reason.
    rig.power(THERMAL);
    let launch = rig.launch();
    let third = rig.sampled(&launch);
    assert_eq!(
        rig.exploration(&third)
            .map(|row| row["refused_reason"].clone()),
        Some(json!("thermal_serious"))
    );
    rig.complete(launch, &third);
    held(&third, "thermal_serious");
    assert_eq!(
        rig.window(),
        json!({"window": 1, "last_reason": null, "power_reason": "thermal_serious"})
    );
    let explored =
        rig.rows("SELECT count(*) AS n FROM policy_explorations WHERE outcome='explored'");
    assert_eq!(explored, [json!({"n": 0})]);
}

/// NFR-028 item 5: on AC with nominal pressure the same run grows the
/// window and the next job explores, exactly as without power input; no
/// row carries a power reason.
#[test]
fn nfr_028_an_ac_sample_grows_and_explores_as_before() {
    let _serial = coordination::serial();
    let rig = Rig::start(AC);
    let first = rig.train();
    assert_eq!(
        rig.window(),
        json!({"window": 2, "last_reason": "window_grown", "power_reason": null})
    );
    let launch = rig.launch();
    let second = rig.sampled(&launch);
    let row = rig.exploration(&second).expect("an exploration");
    assert_eq!(
        (&row["outcome"], &row["refused_reason"], &row["base"]),
        (&json!("explored"), &Value::Null, &json!(2)),
        "{row}"
    );
    assert!(row["chosen"] == 1 || row["chosen"] == 3, "{row}");
    rig.complete(launch, &second);
    for job in [&first, &second] {
        let decisions = rig.decisions(job);
        assert!(!decisions.is_empty());
        assert!(
            decisions.iter().all(|d| d["power_reason"].is_null()),
            "{decisions:?}"
        );
    }
}

/// NFR-028 item 6: with `learning.enabled` OFF the power input changes
/// nothing: a clean job on battery records no power reason, pauses no
/// exploration and writes no window row (with learning ON the same run is
/// held and stamped, see above).
#[test]
fn nfr_028_learning_off_freezes_the_power_input() {
    let _serial = coordination::serial();
    let rig = Rig::start(BATTERY);
    rig.switch("learning.enabled", "off");
    let job = rig.train();
    let decisions = rig.decisions(&job);
    assert!(!decisions.is_empty());
    assert!(
        decisions.iter().all(|d| d["power_reason"].is_null()),
        "{decisions:?}"
    );
    let frozen = rig.rows(
        "SELECT (SELECT count(*) FROM policy_adaptive_windows) AS windows,
           (SELECT count(*) FROM policy_explorations) AS explorations,
           (SELECT count(*) FROM policy_decisions WHERE power_reason IS NOT NULL) AS held",
    );
    assert_eq!(
        frozen,
        [json!({"windows": 0, "explorations": 0, "held": 0})]
    );
}
