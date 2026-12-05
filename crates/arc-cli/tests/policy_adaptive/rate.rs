//! Observed pressure alternation, rate limiting, switch OFF, and regression rollback.

use crate::{
    guard,
    rig::{finish, sampled, sampled_all, waits, window_fields, Launch, Rig},
    BUILD, LINT, MIB, TEST, TYPECHECK,
};
use serde_json::{json, Value};

// learning::admission::compose restores static reservations on both
// adaptive regressions (task 3), so the guard also asserts the exact
// fallback_l0 grant reason and the static CPU and memory of the real Lint and
// Build holders and contenders.
const CHECK_FULL_L0_GRANTS: bool = true;

pub(super) fn exercise() {
    let _serial = crate::coordination::serial();
    let rig = Rig::start(
        json!({"min_samples": 1, "confidence_threshold": 0.6, "hysteresis_count": 2,
               "adaptive_interval_ms": 3_600_000u64, "regression_window_jobs": 1,
               "exploration_budget": 0}),
        "8000",
    );
    let key = "traffic.adaptive";

    assert_eq!(
        rig.daemon.json(&["switch", "get", key]),
        json!({"key": key, "enabled": true, "revision": 0})
    );
    let trained = train_windows(&rig);
    let candidate = guard::launch_candidate(&rig, "build", 2048 * MIB);

    let off_holder = rig.launch(&["tsc", "--noEmit"]);
    rig.daemon.set_pressure("Warning");
    let t1 = rig.launch(&["gradle", "test"]);
    let t2 = rig.launch(&["gradle", "test"]);
    let [warn_a, warn_b, _, held] = rig.together(
        [&t1, &t2, &candidate, &off_holder],
        "the Warning Tests, zero-swap Build and switch-OFF holder sampled together",
        |i, job| {
            sampled(job)
                && match i {
                    0 | 1 => job["overlap"] == 2 && job["pressure"] == "warning",
                    2 => job["first_swap"] == 0,
                    _ => job["active_permit"] == 1 && job["samples"].is_u64(),
                }
        },
    );
    rig.finalized_all(&trained.iter().collect::<Vec<_>>());
    assert_grown(&rig, LINT, 4);
    assert_grown(&rig, TYPECHECK, 4);
    for job in [&warn_a, &warn_b] {
        assert_eq!(job["active_permit"], 1, "{job}");
        assert_eq!((&job["first_swap"], &job["swap"]), (&json!(0), &json!(0)));
    }

    // Release the sampled Warning pair while adaptation is still ON. Their
    // terminal outcomes keep the Warning pressure and flat zero swap.
    for job in [&warn_a, &warn_b] {
        rig.release_sample(job, 0, 0);
    }
    for launch in [t1, t2] {
        assert_eq!(launch.wait().code(), Some(0));
    }
    let warned = [&warn_a["id"], &warn_b["id"]];
    rig.finalized_all(&warned);
    let jobs = rig.jobs();
    for id in warned {
        let outcome = jobs.iter().find(|job| &job["id"] == id).unwrap();
        assert_eq!(outcome["state"], "SUCCEEDED", "{outcome}");
        assert_eq!(outcome["pressure"], "warning", "{outcome}");
        assert_eq!(outcome["overlap"], 2, "{outcome}");
        assert_eq!(outcome["first_swap"], 0, "{outcome}");
        assert_eq!(outcome["swap"], 0, "{outcome}");
    }

    // R-013: the stressed streak reached the hysteresis but not the interval.
    assert_eq!(
        window_fields(&rig, TEST),
        (json!(2), json!(2), json!("shrink"), json!(2))
    );
    let changes = rig.audits(TEST);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0]["reason"], "window_grown");

    // The OFF interval's Meter pass also publishes the Normal/600 MiB pair.
    // Running observations are frozen while OFF, so the held Build records
    // its swap growth only after the gate is ON again.
    assert_adaptation_off(&rig, key, off_holder, &held);

    // The published pair is the launch boundary of the recovery Test and
    // the Lint candidate. The held Build shares their first ON pass.
    rig.host_sample("normal", 600 * MIB);
    let recovered = rig.launch(&["gradle", "test"]);
    let lint = guard::launch_candidate(&rig, "lint", 1024 * MIB);
    let build_job = rig.until(
        &candidate,
        "the held Build observed the swap growth",
        |job| sampled(job) && job["first_swap"] == 0 && job["swap"] == 600 * MIB,
    );
    rig.release_sample(&build_job, 0, 0);
    assert_eq!(rig.daemon.json(&["switch", "get", key])["revision"], 2);
    assert_eq!(
        rig.daemon.policy_changes(key),
        [
            json!({"before": 1, "after": 0}),
            json!({"before": 0, "after": 1})
        ]
    );
    let [recovered_job, lint_job] = rig.together(
        [&recovered, &lint],
        "recovery and regression evidence in the Normal phase",
        |i, job| {
            sampled(job)
                && job["pressure"] == "normal"
                && job["first_swap"] == 600 * MIB
                && job["swap"] == 600 * MIB
                && (i == 1 || job["overlap"] == 1)
        },
    );
    let done = [(recovered, recovered_job, 0), (lint, lint_job, 1)];
    for (_, job, code) in &done {
        rig.release_sample(job, *code, 0);
    }
    let ids = done.map(|(launch, job, code)| {
        assert_eq!(launch.wait().code(), Some(i32::from(code)));
        job["id"].clone()
    });
    assert_eq!(candidate.wait().code(), Some(0));
    rig.finalized_all(&[&ids[1], &build_job["id"]]);

    // POL-007: both regressions return to L0 at once with fallback_reason.
    for (prefix, reason) in [
        (LINT, "failure_rate_regression"),
        (BUILD, "swap_growth_regression"),
    ] {
        let w = rig.window(prefix).unwrap();
        assert_eq!(
            (&w["window"], &w["previous_window"], &w["version"]),
            (&json!(1), &json!(2), &json!(3)),
            "{w}"
        );
        assert_eq!(
            (&w["last_reason"], &w["fallback_reason"]),
            (&json!("fallback_l0"), &json!(reason))
        );
        let audits = rig.audits(prefix);
        assert_eq!(audits.len(), 2, "{audits:?}");
        assert_eq!(audits[0]["reason"], "window_grown");
        let audit = &audits[1];
        assert_eq!(audit["reason"], "fallback_l0");
        assert_eq!(audit["evidence"]["fallback_reason"], reason);
        assert_eq!(audit["evidence"]["signature"], w["signature"]);
        assert_eq!(audit["evidence"]["policy_version"], "arc-l1-learning-v1");
        assert_eq!(
            (
                &audit["evidence"]["window_before"],
                &audit["evidence"]["window_after"]
            ),
            (&json!(2), &json!(1))
        );
        let served = rig.served(prefix).unwrap();
        assert_eq!(served["fallback_reason"], reason);
        assert_eq!(served["window"], 1);
        assert_eq!(served["static_window"], 1);
    }
    assert_eq!(rig.window(LINT).unwrap()["recent_failure_rate"], 1.0);
    assert_eq!(
        rig.window(BUILD).unwrap()["recent_swap_growth_bytes"],
        600 * MIB
    );

    guard::assert_static_window_grants_after_anomalies(&rig, CHECK_FULL_L0_GRANTS);
    rig.finalized(&ids[0]);
    let recovered = rig
        .jobs()
        .into_iter()
        .find(|job| job["id"] == ids[0])
        .unwrap();
    assert_eq!(recovered["state"], "SUCCEEDED", "{recovered}");
    assert_eq!(recovered["pressure"], "normal", "{recovered}");
    assert_eq!(recovered["overlap"], 1, "{recovered}");
    assert_eq!(recovered["first_swap"], 600 * MIB, "{recovered}");
    assert_eq!(recovered["swap"], 600 * MIB, "{recovered}");
    assert_eq!(
        window_fields(&rig, TEST),
        (json!(2), json!(2), json!("grow"), json!(1))
    );
    assert_eq!(rig.audits(TEST), changes);
}

fn train_windows(rig: &Rig) -> Vec<Value> {
    let first = [
        rig.launch(&["gradle", "test"]),
        rig.launch(&["gradle", "lint"]),
        rig.launch(&["tsc", "--noEmit"]),
    ];
    rig.together(
        first.each_ref(),
        "the first Test, Lint and Typecheck holding static permits",
        |_, job| job["state"] == "RUNNING" && job["active_permit"] == 1,
    );
    let build = rig.launch(&["gradle", "build"]);
    crate::policy_daemon::eventually(
        "the BUILD window row",
        || rig.window(BUILD),
        Option::is_some,
    );
    rig.governor("pause");
    let early = [
        build,
        rig.launch(&["gradle", "build"]),
        rig.launch(&["gradle", "test"]),
    ];
    let second = [
        rig.launch(&["gradle", "lint"]),
        rig.launch(&["tsc", "--noEmit"]),
    ];
    rig.together(
        [&early[0], &early[1], &early[2], &second[0], &second[1]],
        "both Builds and the second Test, Lint and Typecheck running through the pause",
        |_, job| job["state"] == "RUNNING",
    );
    rig.governor("resume");

    // Both training batches can share a Meter publication. Keep the second
    // Lint and Typecheck live until the first outcomes prove hysteresis.
    let seeds = sampled_all(rig, first.into_iter().chain(early).collect());
    let second = sampled_all(rig, second.into());
    assert!(seeds
        .iter()
        .chain(&second)
        .all(|(_, job)| job["pressure"] == "normal"));
    let first = finish(rig, seeds, &[0, 0, 0, 0, 0, 0]);
    rig.finalized_all(&first.iter().collect::<Vec<_>>());
    for prefix in [LINT, TYPECHECK] {
        assert_eq!(
            window_fields(rig, prefix),
            (json!(1), json!(1), json!("grow"), json!(1)),
            "{prefix}"
        );
        assert!(rig.audits(prefix).is_empty(), "{prefix}");
    }
    assert_grown(rig, BUILD, 2);
    assert_grown(rig, TEST, 4);
    finish(rig, second, &[0, 0])
}

fn assert_grown(rig: &Rig, prefix: &str, bound: u32) {
    let window = rig.window(prefix).unwrap();
    assert_eq!(
        (&window["window"], &window["version"], &window["l0_bound"]),
        (&json!(2), &json!(2), &json!(bound)),
        "{window}"
    );
    let audits = rig.audits(prefix);
    assert_eq!(audits.len(), 1, "{audits:?}");
    assert_eq!(audits[0]["reason"], "window_grown");
}

fn assert_adaptation_off(rig: &Rig, key: &str, holder: Launch, held: &Value) {
    rig.switch(key, "off");
    rig.switch(key, "off");
    let frozen_state = rig.adaptive_state(TYPECHECK);
    let frozen_audit = rig.audits(TYPECHECK);
    assert_eq!(
        rig.daemon.json(&["policy", "windows"])["adaptive_enabled"],
        false
    );
    let contender = rig.launch(&["tsc", "--noEmit"]);
    assert_eq!(waits(rig, &contender, "class_window")[2], Value::Null);
    assert_eq!(rig.job(&contender).unwrap()["active_permit"], 0);
    rig.daemon.set_pressure("Normal");
    rig.daemon.set_swap(600 * MIB);
    rig.release_sample(held, 0, 0);
    assert_eq!(holder.wait().code(), Some(0));
    let off = rig.until(
        &contender,
        "the OFF contender's running Meter sample",
        sampled,
    );
    assert_eq!(off["active_permit"], 1, "{off}");
    assert!(off["samples"].is_null(), "{off}");
    rig.release_sample(&off, 0, 0);
    assert_eq!(contender.wait().code(), Some(0));
    rig.off_finalized(&[&held["id"], &off["id"]]);
    assert_eq!(rig.adaptive_state(TYPECHECK), frozen_state);
    assert_eq!(rig.audits(TYPECHECK), frozen_audit);
    rig.switch(key, "on");
}
