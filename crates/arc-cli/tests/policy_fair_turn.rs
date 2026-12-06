//! Phase 4 integration (task-3): a project fair turn granted under a
//! confident learned estimate keeps its evidence and reacts to Critical
//! underprediction (MTR-013, MET-028, AT-POL-02, POL-004) through built
//! `arcctl exec -- cargo`, an injected-pressure daemon and the offline load
//! child. Every job, measurement, permit and decision is production code.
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

#[allow(dead_code)] // This target uses a subset of Lane A's rig.
#[path = "policy_learning/rig.rs"]
mod rig;

use policy_daemon::{eventually, Mode};
use rig::{Rig, Spawn, FAILED_OPEN, GIB, MIB};
use serde_json::{json, Value};

fn set_pressure(rig: &Rig, control: &str, expected: &str) {
    rig.daemon.set_pressure(control);
    eventually(
        "the Meter reflects the selected pressure",
        || rig.daemon.json(&["meter", "snapshot"]),
        |snapshot| snapshot["host"]["memory_pressure"]["reading"]["value"] == expected,
    );
}

/// Contention between a trained and an untrained signature: each queued
/// candidate is evaluated under its own effective policy. One trained Test
/// holds a permit. The other project's untrained Test then waits at its
/// static window of 1 as the queue head. The trained signature's next Test,
/// queued later, fits under its own learned window of 2 and is backfilled
/// while the holder runs. Evaluated under the trained window, the head would
/// look as if it fits, so nothing would backfill until the holder ended.
/// Under the untrained static window, the trained Test would look as if it
/// does not fit. The untrained Test is granted its static reservation only
/// after both trained Tests exit.
fn a_trained_test_backfills_past_an_untrained_waiter(rig: &mut Rig, trained_key: &str) {
    let holder = rig.spawn("test", MIB, true);
    eventually(
        "the trained holder RUNNING with a permit",
        || (rig.state(&holder.job), rig.permit(&holder.job)),
        |(state, permit)| state == "RUNNING" && permit.is_object(),
    );
    let untrained = rig.spawn_with(Spawn {
        other: true,
        ..Spawn::new("test", MIB, true)
    });
    rig.wait_decision(&untrained.job, "wait", "class_window");
    assert!(rig.permit(&untrained.job).is_null());

    let trained = rig.spawn("test", MIB, true);
    let evidence = rig.wait_decision(&trained.job, "admit", "backfill");
    assert_eq!(evidence["signature"], trained_key, "{evidence}");
    assert_eq!(evidence["window_after"], 2, "{evidence}");
    assert!(rig.permit(&trained.job).is_object());
    assert_eq!(rig.state(&holder.job), "RUNNING");
    assert!(rig.permit(&untrained.job).is_null());
    assert!(rig
        .decisions(&untrained.job)
        .iter()
        .all(|(kind, _, _)| kind != "admit"));

    holder.release();
    holder.finish();
    trained.release();
    trained.finish();
    rig.wait_decision(&untrained.job, "admit", "admitted");
    let permit = rig.permit(&untrained.job);
    assert_eq!(
        (&permit["cpu"], &permit["memory"]),
        (&json!(1_000), &json!(GIB))
    );
    untrained.release();
    untrained.finish();
}

/// The Test window grows from 1 to 2 with adaptation ON. The main project
/// learns a confident Build signature (two folded samples). The second
/// project then holds the Build window with a fresh static grant and queues
/// a Build first. The main project's Build, queued
/// second, is the fair head (its project was granted a Build less recently),
/// so it is admitted on a fair turn with its learned P95 reservation, and
/// that grant's row, history entry and launch-time re-record carry the
/// learned evidence. A Critical underprediction on that grant makes later
/// admissions use both static reservations and the static Test window.
#[test]
fn a_fair_turn_under_a_confident_learned_estimate_records_its_learned_evidence() {
    let _serial = coordination::serial();
    let mut rig = Rig::start(Mode::Pressure, &[]);
    rig.switch("traffic.adaptive", true);
    let rss = 24 * MIB;

    for _ in 0..3 {
        rig.run_sampled("test", rss);
    }
    let test_key = rig.only_key("TEST");
    let test_growth = eventually(
        "the Test signature grows its adaptive window",
        || {
            rig.audits().into_iter().find(|row| {
                row["reason"] == "window_grown" && row["evidence"]["signature"] == test_key
            })
        },
        Option::is_some,
    )
    .unwrap();
    assert_eq!(test_growth["evidence"]["window_before"], 1);
    assert_eq!(test_growth["evidence"]["window_after"], 2);
    a_trained_test_backfills_past_an_untrained_waiter(&mut rig, &test_key);

    // Two completed Builds of the main project make its signature confident.
    rig.run_sampled("build", rss);
    rig.run_sampled("build", rss);
    let key = eventually(
        "the main project's Build statistics",
        || {
            rig.daemon
                .rows("SELECT signature_key FROM policy_learning_stats WHERE job_class='BUILD'")
        },
        |rows| !rows.is_empty(),
    )[0]["signature_key"]
        .as_str()
        .unwrap()
        .to_owned();
    let stats = rig.wait_samples(&key, 2);
    assert!(stats["confidence"].as_f64().unwrap() >= 0.6, "{stats}");
    let p95 = stats["p95_peak_rss_bytes"].as_u64().unwrap();
    let predicted_cpu = stats["ewma_cpu_core_seconds"].as_f64().unwrap();
    let grown_rss = 128 * MIB;
    assert!(p95 < grown_rss, "{stats}");

    // The other project's static Build holds the window; its next Build
    // queues first, the main project's Build second.
    let holder = rig.spawn_with(Spawn {
        other: true,
        ..Spawn::new("build", MIB, true)
    });
    rig.wait_decision(&holder.job, "admit", "admitted");
    assert_eq!(rig.permit(&holder.job)["memory"], 2 * GIB);
    let first = rig.spawn_with(Spawn {
        other: true,
        ..Spawn::new("build", MIB, true)
    });
    rig.wait_decision(&first.job, "wait", "class_window");
    let fair = rig.spawn("build", grown_rss, true);
    rig.wait_decision(&fair.job, "wait", "class_window");
    assert!(rig.permit(&first.job).is_null() && rig.permit(&fair.job).is_null());

    holder.release();
    holder.finish();
    rig.wait_sampled(&fair, grown_rss);
    let evidence = rig.wait_decision(&fair.job, "admit", "project_fair_turn");
    assert_eq!(evidence["admission_learning_reason"], "learned_estimate");
    assert_eq!(evidence["signature"], key.as_str(), "{evidence}");
    assert_eq!(evidence["policy_version"], "arc-l1-learning-v1");
    assert_eq!(evidence["sample_count"], 2);
    assert_eq!(evidence["p95_memory_bytes"], p95);
    assert_eq!(evidence["reservation_memory_before_bytes"], 2 * GIB);
    assert_eq!(evidence["reservation_memory_after_bytes"], p95);
    assert_eq!(evidence["reservation_cpu_before_millis"], 2000);
    let grant_cpu = evidence["admission_cpu_core_seconds"].as_f64().unwrap();
    assert!((grant_cpu - predicted_cpu).abs() < 1e-9);
    assert_eq!(evidence["pressure"], "normal");
    // The permit holds the learned reservation (unless a TRF-016 raise from
    // that reservation followed); every admit row of the fair grant,
    // including the launch-time re-record, is the fair turn with the same
    // evidence.
    let decisions = rig.decisions(&fair.job);
    match decisions.iter().find(|(_, r, _)| r == "reservation_raised") {
        Some((_, _, raised)) => assert_eq!(raised["reservation_memory_before_bytes"], p95),
        None => assert_eq!(rig.permit(&fair.job)["memory"], p95),
    }
    let admits: Vec<(String, String, Value)> = decisions
        .into_iter()
        .filter(|(kind, _, _)| kind == "admit")
        .collect();
    assert!(!admits.is_empty());
    for (_, reason, recorded) in &admits {
        assert_eq!(
            (reason.as_str(), recorded),
            ("project_fair_turn", &evidence)
        );
    }
    // The fair Build holds the window while the earlier Build waits.
    assert_eq!(rig.state(&fair.job), "RUNNING");
    assert!(rig.permit(&first.job).is_null());
    assert!(rig
        .decisions(&first.job)
        .iter()
        .all(|(kind, _, _)| kind != "admit"));

    // The decision-history read the desktop explanation uses serves the
    // fair-turn entry with its learned evidence.
    let document = rig.daemon.json(&["job", "diagnostics", &fair.job]);
    let entries = document["decision_history"]["decisions"]
        .as_array()
        .unwrap_or_else(|| panic!("{document}"));
    let served: Vec<&Value> = entries.iter().filter(|e| e["kind"] == "admit").collect();
    assert!(!served.is_empty(), "{document}");
    let mut public_evidence = evidence;
    let public_fields = public_evidence.as_object_mut().unwrap();
    public_fields.remove("admission_learning_reason");
    public_fields.remove("admission_cpu_core_seconds");
    for entry in served {
        assert_eq!(
            (&entry["reason"], &entry["evidence"]),
            (&json!("project_fair_turn"), &public_evidence),
            "{document}"
        );
    }

    // The same grant must retain its learned reservation basis during a
    // Critical sample, regardless of its public fairness reason.
    set_pressure(&rig, "Critical", "critical");
    let fallback = eventually(
        "Critical underprediction from the fair-turn grant is audited",
        || rig.audits(),
        |rows| {
            rows.iter().any(|row| {
                row["reason"] == "fallback_l0" && row["evidence"]["signature"] == key.as_str()
            })
        },
    );
    let evidence = &fallback
        .iter()
        .find(|row| row["reason"] == "fallback_l0" && row["evidence"]["signature"] == key.as_str())
        .unwrap()["evidence"];
    assert_eq!(evidence["fallback_reason"], "under_prediction_critical");
    assert_eq!(evidence["pressure"], "critical");
    assert_eq!(evidence["reservation_memory_before_bytes"], p95);
    assert!(evidence["reservation_memory_after_bytes"].as_u64().unwrap() >= grown_rss);
    assert_eq!(rig.state(&fair.job), "RUNNING");
    assert!(rig.permit(&first.job).is_null());

    set_pressure(&rig, "Normal", "normal");
    fair.release();
    let fair_id = fair.finish();
    rig.wait_decision(&first.job, "admit", "fallback_l0");
    assert_eq!(rig.permit(&first.job)["memory"], 2 * GIB);
    first.release();
    first.finish();

    // Both static Test reservations fit the default budget. The second
    // Test must still wait at L0 window 1 while the first holds its permit.
    let active_test = rig.spawn("test", MIB, true);
    let l0 = rig.wait_decision(&active_test.job, "admit", "fallback_l0");
    assert_eq!(l0["fallback_reason"], "under_prediction_critical");
    assert_eq!(rig.permit(&active_test.job)["memory"], GIB);
    assert_eq!(rig.permit(&active_test.job)["cpu"], 1_000);
    let waiting_test = rig.spawn("test", MIB, true);
    let (kind, reason, evidence) = eventually(
        "the second Test gets a class-window wait or a grant",
        || {
            rig.decisions(&waiting_test.job)
                .into_iter()
                .find(|(kind, reason, _)| kind == "admit" || reason == "class_window")
        },
        Option::is_some,
    )
    .unwrap();
    assert_eq!((kind.as_str(), reason.as_str()), ("wait", "class_window"));
    assert_eq!(evidence["fallback_reason"], "under_prediction_critical");
    assert_eq!(evidence["window_before"], 2);
    assert_eq!(evidence["window_after"], 1);
    assert!(rig.permit(&waiting_test.job).is_null());
    active_test.release();
    active_test.finish();
    let l0 = rig.wait_decision(&waiting_test.job, "admit", "fallback_l0");
    assert_eq!(l0["fallback_reason"], "under_prediction_critical");
    assert_eq!(rig.permit(&waiting_test.job)["memory"], GIB);
    waiting_test.release();
    waiting_test.finish();

    // The trained signature itself now receives the static L0 reservation.
    let next = rig.spawn("build", MIB, true);
    let l0 = rig.wait_decision(&next.job, "admit", "fallback_l0");
    assert_eq!(l0["fallback_reason"], "under_prediction_critical");
    assert_eq!(l0["reservation_memory_after_bytes"], 2 * GIB);
    assert_eq!(rig.permit(&next.job)["memory"], 2 * GIB);
    next.release();
    next.finish();

    let prediction = eventually(
        "the fair-turn prediction error reaches the typed read",
        || rig.daemon.json(&["policy", "learning"]),
        |report| {
            report["prediction_errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["job_id"] == fair_id.as_str())
        },
    );
    let error = prediction["prediction_errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["job_id"] == fair_id.as_str())
        .unwrap();
    assert_eq!(error["basis"], "learned");
    assert_eq!(error["predicted_peak_rss_bytes"], p95);
    let error_cpu = error["predicted_cpu_core_seconds"].as_f64().unwrap();
    assert!((error_cpu - grant_cpu).abs() < 1e-9);
    assert!(error["actual_peak_rss_bytes"].as_u64().unwrap() >= grown_rss);
}

/// Resumes a stopped daemon on every exit path.
struct Resume(u32);

impl Drop for Resume {
    fn drop(&mut self) {
        // SAFETY: a plain signal to the fixture's own daemon process.
        unsafe { libc::kill(self.0 as libc::pid_t, libc::SIGCONT) };
    }
}

/// Root cause of the full-run hang of the test above (decision `admit` of a
/// queued Build "not observed within 60 s; last: wait/class_window"): a
/// queued wrapper gives each poll exchange 1.8 s. When the daemon cannot
/// answer one poll in time (here: stopped; on the loaded runner host: a
/// stall), the wrapper fails open by design, prints `TRACKING_UNCERTAIN`,
/// runs its command unmanaged and never polls again, so its job keeps only
/// its earlier `wait/class_window` decision and no admission is ever
/// recorded. `Rig::wait_decision` now names that cause as soon as the
/// notice appears instead of waiting out its 60 s watchdog; without that
/// change this test fails, because the wait ends only at the watchdog and
/// its message is the watchdog's. The failed-open command still runs once
/// to its normal end. Every wait is on observed state.
#[test]
fn a_queued_wrapper_that_fails_open_is_named_at_once_not_after_the_watchdog() {
    let _serial = coordination::serial();
    let mut rig = Rig::start(Mode::Pressure, &[]);
    let holder = rig.spawn("build", MIB, true);
    rig.wait_decision(&holder.job, "admit", "admitted");
    let queued = rig.spawn("build", MIB, true);
    rig.wait_decision(&queued.job, "wait", "class_window");
    assert!(rig.permit(&queued.job).is_null());

    let pid = rig.daemon.process.as_ref().unwrap().child.id();
    // SAFETY: a plain signal to the fixture's own daemon process.
    assert_eq!(unsafe { libc::kill(pid as libc::pid_t, libc::SIGSTOP) }, 0);
    let resume = Resume(pid);
    eventually(
        "the queued wrapper reports that it failed open",
        || rig.notices(),
        |notices| notices.iter().any(|n| n.contains("TRACKING_UNCERTAIN")),
    );
    drop(resume);

    let named = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rig.wait_decision(&queued.job, "admit", "admitted")
    }))
    .expect_err("a failed-open job is never admitted");
    let message = named.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(message.starts_with(FAILED_OPEN), "{message}");
    assert!(message.contains("class_window"), "{message}");
    assert!(rig.permit(&queued.job).is_null());

    holder.release();
    holder.finish();
    queued.release();
    queued.finish();
}
