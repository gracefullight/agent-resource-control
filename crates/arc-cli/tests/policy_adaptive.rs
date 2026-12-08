//! Phase 4 Lane B (task-2b): Adaptive Execution Windows and the regression
//! guard (POL-005, POL-007, AT-POL-01, TRF-011, R-013, `traffic.adaptive`)
//! through built `arcctl exec`, the offline stub toolchain (`gradle`, `tsc`)
//! and the injected-sample daemon (`arc-pressure-daemon-fixture`: only
//! memory pressure and swap are injected). Every job, measurement, permit,
//! window and decision is production code; window, observation, decision and
//! audit rows are observed directly and nothing is asserted from elapsed
//! time. Thresholds come only from the explicit tuning file.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "policy_adaptive/diagnostics.rs"]
mod diagnostics;
#[path = "policy_adaptive/guard.rs"]
mod guard;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "governor/meter_settled.rs"]
mod meter_settled;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "policy_adaptive/prepared.rs"]
mod prepared;
#[path = "policy_adaptive/rate.rs"]
mod rate;
#[path = "policy_adaptive/rig.rs"]
mod rig;
#[path = "policy_adaptive/rows.rs"]
mod rows;
#[path = "policy_adaptive/signals.rs"]
mod signals;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use policy_daemon::eventually;
use rig::{sampled, waits, window_fields, Launch, Rig};
use serde_json::{json, Value};

const MIB: u64 = 1024 * 1024;
const BUILD: &str = "BUILD|GRADLE|";
const TEST: &str = "TEST|GRADLE|";
const LINT: &str = "LINT|GRADLE|";
const TYPECHECK: &str = "TYPECHECK|JAVASCRIPT|";

/// AT-POL-01 (with POL-005 items 1, 2, 5, 6, TRF-011 items 1-2 and R-013
/// item 3): `learning.enabled` OFF freezes an already learned signature
/// through Meter finalization; two clean
/// Gradle-like builds grow the build window by one step once confidence
/// reaches its threshold, while one clean Lint (1 of 2 samples) meets the
/// hysteresis but not confidence and does not grow; the build window never
/// passes its L0 bound (a further confident clean run keeps it there); two
/// concurrent builds that repeatedly overlap, under injected Warning (the
/// SRS "High") with swap growth, shrink the window by one step while the
/// other build keeps running under Warning, the next build's admission
/// waits on the shrunk window with the learned evidence, and no build is
/// terminated. POL-005 item 5 and Safety Envelope 11.6 (b), floor: a
/// window at 1 never steps below 1. The Lint window (1) receives two
/// stressed outcomes (two Lint runs overlapping under Warning, one started
/// unreserved through the production Governor pause) that meet the shrink
/// streak (hysteresis 1, interval 1 ms): the raw stored row keeps window 1
/// at version 1 with the streak recorded and no audit, where a step below 1
/// would change the row or roll the completion hook back.
#[test]
fn at_pol_01_overlapping_warning_builds_shrink_the_next_admission_window() {
    let _serial = coordination::serial();
    let rig = Rig::start(
        json!({"min_samples": 2, "confidence_threshold": 0.6, "hysteresis_count": 1,
               "adaptive_interval_ms": 1, "regression_window_jobs": 2,
               "regression_swap_growth_bytes": 512 * MIB, "exploration_budget": 0}),
        "4000",
    );
    let build = ["gradle", "build"];

    // The smaller reservations share the static budget. The queued Build
    // gets its static row before both Build seeds start during the pause.
    let typecheck = rig.launch(&["tsc", "--noEmit"]);
    let gate = rig.launch(&["gradle", "lint"]);
    let signal_training = signals::Training::queue(&rig, typecheck, &gate);
    let first = rig.launch(&build);
    eventually(
        "the static Build row",
        || rig.window(BUILD),
        Option::is_some,
    );
    rig.governor("pause");
    let second = rig.launch(&build);
    let lint = rig.launch(&["gradle", "lint"]);
    let signal_training = signal_training.start(&rig);
    assert_eq!(
        window_fields(&rig, BUILD),
        (json!(1), json!(1), Value::Null, json!(0))
    );
    let (signal_training, clean) =
        signal_training.finish_first_sample(&rig, [&first, &second], &gate, &lint);
    rig.governor("resume");
    for launch in [first, second, gate] {
        assert_eq!(launch.wait().code(), Some(0));
    }
    rig.finalized_all(&clean.iter().map(|job| &job["id"]).collect::<Vec<_>>());
    let signals = signal_training.start_trials(&rig);

    // Growth is gated by confidence: the Lint's one clean run meets the
    // hysteresis (count 1) but its confidence is 0.5 (one of two samples).
    assert_eq!(
        window_fields(&rig, LINT),
        (json!(1), json!(1), json!("grow"), json!(1))
    );
    assert!(rig.audits(LINT).is_empty());
    // The two clean builds reach confidence 1.0: one step, audited.
    let grown = rig.window(BUILD).unwrap();
    assert_eq!(
        (&grown["window"], &grown["l0_bound"], &grown["version"]),
        (&json!(2), &json!(2), &json!(2))
    );
    assert_eq!(grown["last_reason"], "window_grown");
    let audits = rig.audits(BUILD);
    assert_eq!(audits.len(), 1, "{audits:?}");
    let evidence = &audits[0]["evidence"];
    assert_eq!(audits[0]["reason"], "window_grown");
    assert_eq!(
        (&evidence["window_before"], &evidence["window_after"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(
        (&evidence["sample_count"], &evidence["confidence_permille"]),
        (&json!(2), &json!(1000))
    );
    assert_eq!(evidence["policy_version"], "arc-l1-learning-v1");

    // Give the future OFF holder a grant that requires the learned second
    // slot. The first holder can exit as soon as that grant is recorded.
    let first_slot = rig.launch(&build);
    rig.until(&first_slot, "the first Build permit", |j| {
        j["state"] == "RUNNING" && j["active_permit"] == 1
    });
    let off_holder = rig.launch(&build);
    rig.until(
        &off_holder,
        "the future OFF holder in the learned slot",
        |j| j["state"] == "RUNNING" && j["active_permit"] == 1,
    );
    let first_slot_id = rig.release(&first_slot, 0)["id"].clone();
    assert_eq!(first_slot.wait().code(), Some(0));
    let signals = signals.observe_zero(&rig);

    // Publish the flat-swap baseline for the upcoming Typechecks while
    // Learning is OFF. Only the already observed Tests will see growth.
    let extra = assert_learning_off_finalization(&rig, off_holder, &first_slot_id);

    // The actual clean ceiling trial, first Warning Build and both
    // independent signal pairs share their Normal publication.
    let capped = rig.launch(&build);
    let row = rig.window(LINT).unwrap();
    assert_eq!((&row["window"], &row["version"]), (&json!(1), &json!(1)));
    let lint2 = rig.launch(&["gradle", "lint"]);
    rig.until(&lint2, "the second floor Lint RUNNING", |j| {
        j["state"] == "RUNNING" && j["active_permit"] == 1
    });
    let (signals, capped_job, [a, b]) = signals.finish(&rig, capped, || {
        let a = rig.launch(&build);
        rig.until(&a, "a in the first learned Build slot", |j| {
            j["state"] == "RUNNING" && j["active_permit"] == 1
        });
        let b = rig.launch(&build);
        rig.until(&b, "b in the second learned Build slot", |j| {
            j["state"] == "RUNNING" && j["active_permit"] == 1
        });
        [a, b]
    });
    // AT-POL-01: the two concurrent builds overlap under injected Warning
    // (the SRS "High") with swap growth.
    rig.daemon.set_pressure("Warning");
    rig.daemon.set_swap(128 * MIB);
    let stressed =
        |j: &Value| j["state"] == "RUNNING" && j["overlap"] == 2 && j["pressure"] == "warning";
    let [job_a, job_b, lint_a, lint_b] = rig.together(
        [&a, &b, &lint, &lint2],
        "the Build and Lint pairs overlapping under Warning",
        |i, j| {
            stressed(j)
                && j["swap"] == 128 * MIB
                && (i >= 2
                    || j["first_swap"] == signals::SWAP_GROWTH
                    || j["first_swap"] == 128 * MIB)
        },
    );
    let lint_jobs = [lint_a, lint_b];
    rig.daemon.set_swap(192 * MIB);
    signals.assert_shrinks(&rig);

    // The at-bound run's completion recorded the grow streak but never
    // stepped past L0: the raw stored row keeps window 2 at version 2 with
    // no new audit (a broken bound would step or roll the hook back).
    rig.finalized(&capped_job["id"]);
    let observed = rig.jobs().into_iter().find(|j| j["id"] == capped_job["id"]);
    let observed = observed.unwrap();
    assert_eq!(
        (
            &observed["pressure"],
            &observed["first_swap"],
            &observed["swap"]
        ),
        (
            &json!("normal"),
            &json!(signals::SWAP_GROWTH),
            &json!(signals::SWAP_GROWTH)
        )
    );
    let (size, version, pending, count) = window_fields(&rig, BUILD);
    assert_eq!(
        (size, version, pending),
        (json!(2), json!(2), json!("grow"))
    );
    assert!((1..=2).contains(&count.as_u64().unwrap()), "{count}");
    let at_bound = rig.window(BUILD).unwrap();
    assert_eq!(
        (&at_bound["l0_bound"], &at_bound["last_reason"]),
        (&json!(2), &json!("window_grown"))
    );
    assert_eq!(rig.audits(BUILD).len(), 1);
    let admitted = rig.decisions(&job_b["id"]);
    assert!(
        admitted.iter().any(|d| d[0] == "admit"
            && (d[1] == "window_grown" || d[1] == "learned_estimate")
            && d[2]["window_before"] == 1
            && d[2]["window_after"] == 2),
        "{admitted:?}"
    );
    let first_warning = [&job_a, &job_b].map(|job| job["samples"].as_u64().unwrap());
    let first_swap = [&job_a, &job_b].map(|job| job["first_swap"].as_u64().unwrap());
    let [fresh_a, fresh_b] = rig.together(
        [&a, &b],
        "fresh Warning samples during the same overlap",
        |i, j| {
            stressed(j)
                && j["swap"] == 192 * MIB
                && j["first_swap"] == first_swap[i]
                && j["samples"].as_u64().unwrap() > first_warning[i]
        },
    );
    for job in [&fresh_a, &lint_jobs[0], &lint_jobs[1]] {
        rig.release_sample(job, 0, 0);
    }
    for launch in [a, lint, lint2] {
        assert_eq!(launch.wait().code(), Some(0));
    }
    rig.finalized_all(&[&job_a["id"], &lint_jobs[0]["id"], &lint_jobs[1]["id"]]);
    // Floor: both stressed Lint outcomes met the shrink streak at window 1;
    // the raw stored row stays at window 1, version 1, with no audit.
    assert_eq!(
        window_fields(&rig, LINT),
        (json!(1), json!(1), json!("shrink"), json!(2))
    );
    let floor = rig.window(LINT).unwrap();
    assert_eq!(
        (&floor["last_reason"], &floor["previous_window"]),
        (&Value::Null, &Value::Null)
    );
    assert!(rig.audits(LINT).is_empty());
    // One step down while the other build is still RUNNING.
    let shrunk = rig.window(BUILD).unwrap();
    assert_eq!(
        (
            &shrunk["window"],
            &shrunk["previous_window"],
            &shrunk["version"]
        ),
        (&json!(1), &json!(2), &json!(3))
    );
    assert_eq!(shrunk["last_reason"], "window_shrunk");
    assert_eq!(rig.job(&b).unwrap()["state"], "RUNNING");
    let audit = rig.audits(BUILD).pop().unwrap();
    assert_eq!(audit["reason"], "window_shrunk");
    let evidence = &audit["evidence"];
    assert_eq!(
        (&evidence["window_before"], &evidence["window_after"]),
        (&json!(2), &json!(1))
    );
    assert_eq!(evidence["pressure"], "warning");
    assert_eq!(
        (&evidence["sample_count"], &evidence["confidence_permille"]),
        (&json!(5 + extra), &json!(1000))
    );
    assert_eq!(evidence["fallback_reason"], Value::Null);

    // The next build's admission waits on the shrunk window, with evidence.
    let next = rig.launch(&build);
    let wait = waits(&rig, &next, "window_shrunk");
    assert_eq!(
        (
            &wait[2]["window_before"],
            &wait[2]["window_after"],
            &wait[2]["sample_count"],
            &wait[2]["confidence_permille"]
        ),
        (&json!(2), &json!(1), &json!(5 + extra), &json!(1000))
    );
    let contender = rig.job(&next).unwrap();
    assert_eq!(contender["active_permit"], 0, "{contender}");
    let served = rig.served(BUILD).unwrap();
    assert_eq!(
        (
            &served["window"],
            &served["static_window"],
            &served["l0_bound"]
        ),
        (&json!(1), &json!(1), &json!(2))
    );
    rig.release_sample(&fresh_b, 0, 0);
    assert_eq!(b.wait().code(), Some(0));
    rig.release(&next, 0);
    assert_eq!(next.wait().code(), Some(0));
    let states = eventually(
        "every build SUCCEEDED",
        || {
            rig.jobs()
                .iter()
                .map(|j| j["state"].clone())
                .collect::<Vec<_>>()
        },
        |states| states.iter().all(|s| s == "SUCCEEDED"),
    );
    assert_eq!(states.len(), 20);
}

fn assert_learning_off_finalization(rig: &Rig, holder: Launch, first_slot_id: &Value) -> u64 {
    let observed = rig.until(&holder, "the learned Build already sampled", sampled);
    assert_eq!(observed["active_permit"], 1);
    assert!(rig
        .decisions(&observed["id"])
        .iter()
        .any(|decision| { decision[0] == "admit" && decision[2]["window_after"] == 2 }));
    let first_slot = eventually(
        "the first slot released",
        || {
            rig.jobs()
                .into_iter()
                .find(|j| &j["id"] == first_slot_id)
                .unwrap()
        },
        |j| j["state"] == "SUCCEEDED",
    );
    if first_slot["sampled"] == 1 {
        rig.finalized(first_slot_id);
    }
    rig.switch("learning.enabled", "off");
    let frozen_build = rig.adaptive_state(BUILD);
    let frozen_audit = rig.audits(BUILD);
    // The learned Build still holds its permit. The new project waits at
    // the static window and receives a real grant while Learning is OFF.
    let project = rig.daemon.fixture.root.join("unseen-project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    let off = rig.launch_in(&project, &["gradle", "build"]);
    assert_eq!(waits(rig, &off, "class_window")[2], Value::Null);
    assert_eq!(rig.job(&off).unwrap()["active_permit"], 0);
    // The independent Tests have their zero-swap samples. Publish the new
    // baseline before releasing the holder so the OFF contender can share
    // that Meter pass while the Build observations are frozen.
    rig.daemon.set_swap(signals::SWAP_GROWTH);
    rig.release_sample(&observed, 0, 0);
    assert_eq!(holder.wait().code(), Some(0));
    let off_job = rig.until(&off, "the unseen OFF Build's running Meter sample", sampled);
    assert_eq!(off_job["active_permit"], 1, "{off_job}");
    assert!(off_job["project_key"].is_string(), "{off_job}");
    assert_ne!(off_job["project_key"], observed["project_key"]);
    assert!(off_job["samples"].is_null(), "{off_job}");
    rig.release_sample(&off_job, 0, 0);
    assert_eq!(off.wait().code(), Some(0));
    assert!(rig
        .decisions(&off_job["id"])
        .iter()
        .any(|decision| { decision[0] == "admit" && decision[1] == "learning_disabled" }));
    rig.off_finalized(&[&observed["id"], &off_job["id"]]);
    rig.host_sample("normal", signals::SWAP_GROWTH);
    assert_eq!(rig.adaptive_state(BUILD), frozen_build);
    assert_eq!(rig.audits(BUILD), frozen_audit);
    rig.switch("learning.enabled", "on");
    u64::from(first_slot["samples"].is_u64())
}

/// R-013 (with POL-005 items 3-4 and POL-007): one outcome never moves a
/// window (hysteresis); after one step, alternating outcomes cannot step it
/// again inside the rate-limit interval; a grown candidate whose failure
/// rate (Lint) or swap growth (Gradle build) regresses returns to the
/// static L0 window at once with its `fallback_reason`, and the next
/// admission records it. The clean training jobs share a Meter publication,
/// and the second Lint and Typecheck are held until the first outcomes
/// establish the hysteresis boundary.
#[test]
fn r013_one_step_per_interval_and_pol_007_regressions_return_to_l0() {
    rate::exercise();
}
