//! Phase 2 of the Lane A test: TRF-016, AT-POL-02 items 1-2 and POL-006
//! items 4-5 (SRS 11.6 parts a, d and e) through built `arcctl exec --
//! cargo` and the injected-sample daemon (`arc-pressure-daemon-fixture`):
//! only the native memory pressure is injected; every job, measurement,
//! permit and decision is production code. It starts from phase 1's
//! confident Build and Test signatures.
use crate::{
    cost_model::{learned_cpu_millis, Keys, MAX_LEARNED_CPU},
    policy_daemon::eventually,
    rig::{Rig, Run, Spawn, GIB, MIB},
};
use serde_json::Value;

/// The under-predicted Build's tree: its load child and 13 holders sharing
/// one 160 MiB copy-on-write, 2240 MiB of summed RSS, more than the 2 GiB a
/// static Test (1 GiB) and a static Lint (1 GiB) leave of the fixed 4 GiB
/// memory budget.
const SHARED: u64 = 160 * MIB;
const HOLDERS: u32 = 13;
const GROWN: u64 = 2200 * MIB;

fn pressure(rig: &Rig, level: &str) {
    rig.daemon.set_pressure(level);
    let value = level.to_lowercase();
    eventually(
        &format!("the Meter reads {level}"),
        || rig.daemon.json(&["meter", "snapshot"]),
        |s| s["host"]["memory_pressure"]["reading"]["value"] == value.as_str(),
    );
}

fn memory(rig: &Rig, job: &str) -> u64 {
    rig.permit(job)["memory"].as_u64().unwrap()
}

/// The static Test of another project that holds 1 GiB of the memory
/// budget throughout phase 2; started before phase 1's last checks.
pub fn occupy(rig: &mut Rig) -> Run {
    let occupant = rig.spawn_with(Spawn {
        other: true,
        ..Spawn::new("test", MIB, true)
    });
    rig.wait_decision(&occupant.job, "admit", "admitted");
    assert_eq!(memory(rig, &occupant.job), GIB);
    occupant
}

/// A confident learned Build estimate never admits under Critical; once
/// admitted it under-predicts: the running job's reservation is raised to
/// its measured RSS (audited), so a new Lint waits on the memory budget; a
/// Critical sample then returns new admissions to the static L0 policy with
/// `under_prediction_critical`, while every running job runs to its normal
/// end, never signalled.
pub fn under_prediction_raises_the_reservation_and_critical_returns_admission_to_l0(
    rig: &mut Rig,
    keys: &Keys,
    occupant: Run,
) {
    let build = rig.stats(&keys.build);
    let p95 = build["p95_peak_rss_bytes"].as_u64().unwrap();
    assert!(learned_cpu_millis(&build) < MAX_LEARNED_CPU, "{build}");
    assert!(p95 + 2 * GIB <= 4 * GIB, "a learned Build fits");

    // SRS 11.6 (a): under Critical no learned value admits a job.
    pressure(rig, "Critical");
    let grown = rig.spawn_with(Spawn {
        holders: HOLDERS,
        ..Spawn::new("build", SHARED, true)
    });
    rig.wait_decision(&grown.job, "wait", "memory_pressure");
    assert!(rig.permit(&grown.job).is_null());
    assert!(rig
        .decisions(&grown.job)
        .iter()
        .all(|(kind, _, _)| kind != "admit"));

    // Normal: admitted with the learned P95, which under-predicts.
    rig.daemon.set_pressure("Normal");
    let learned = rig.wait_decision(&grown.job, "admit", "learned_estimate");
    assert_eq!(learned["pressure"], "normal");
    assert_eq!(learned["reservation_memory_after_bytes"], p95);

    // TRF-016 item 1: the reservation is raised to the measured RSS.
    let measurement = eventually(
        "the grown tree RSS and active reservation",
        || {
            rig.daemon.rows(&format!(
                "SELECT json_extract(s.process_tree_json,'$.memory_peak_bytes.value') AS peak,
                        p.memory_bytes_est AS reserved
                 FROM job_meter_summaries s JOIN permits p USING(job_id)
                 WHERE p.job_id='{}' AND p.state='ACTIVE'",
                grown.job,
            ))
        },
        |rows| {
            rows.first()
                .and_then(|row| row["peak"].as_u64())
                .is_some_and(|peak| peak >= GROWN)
        },
    );
    assert_eq!(measurement[0]["reserved"], measurement[0]["peak"]);
    let raised = rig.wait_decision(&grown.job, "preserve", "reservation_raised");
    assert_eq!(raised["reservation_memory_before_bytes"], p95);
    assert!(raised["reservation_memory_after_bytes"].as_u64().unwrap() > p95);
    let audited: Vec<Value> = rig
        .audits()
        .into_iter()
        .filter(|a| a["reason"] == "reservation_raised")
        .collect();
    assert!(!audited.is_empty());
    assert_eq!(audited[0]["evidence"]["signature"], keys.build.as_str());
    assert_eq!(
        audited[0]["evidence"]["reservation_memory_before_bytes"],
        p95
    );
    assert!(audited.iter().any(|audit| {
        audit["evidence"]["reservation_memory_after_bytes"] == measurement[0]["peak"]
    }));

    // TRF-016 item 2: a new memory-intensive job waits on the memory budget
    // it would have fitted under the learned reservation.
    let lint = rig.spawn("clippy", MIB, false);
    rig.wait_decision(&lint.job, "wait", "memory_budget");
    let raised = memory(rig, &grown.job);
    assert!(GIB + raised + GIB > 4 * GIB, "{raised}");
    assert!(rig.permit(&lint.job).is_null());

    // AT-POL-02 item 1: under-prediction plus a Critical sample puts the
    // signature in fallback with its reason, audited.
    rig.daemon.set_pressure("Critical");
    let fallen = eventually(
        "the under-prediction fallback",
        || rig.stats(&keys.build),
        |row| row["fallback_reason"] == "under_prediction_critical",
    );
    assert!(fallen["fallback_at_ms"].as_u64().is_some());
    let fallback = rig
        .audits()
        .into_iter()
        .find(|a| a["reason"] == "fallback_l0")
        .expect("fallback audited");
    let evidence = &fallback["evidence"];
    assert_eq!(evidence["fallback_reason"], "under_prediction_critical");
    assert_eq!(evidence["pressure"], "critical");
    assert_eq!(evidence["reservation_memory_before_bytes"], p95);
    // SRS 11.6 (e), AT-POL-02 item 2: the running jobs keep running.
    assert_eq!(rig.state(&occupant.job), "RUNNING");
    assert_eq!(rig.state(&grown.job), "RUNNING");

    // Start recovery while the fixture child exits and its wrapper reaps it.
    rig.daemon.set_pressure("Normal");
    grown.release();
    let next = rig.spawn("test", MIB, false);
    grown.finish();
    // The Lint is admitted under L0 with the recorded fallback reason.
    let lint_admit = rig.wait_decision(&lint.job, "admit", "fallback_l0");
    assert_eq!(lint_admit["fallback_reason"], "under_prediction_critical");
    assert_eq!(memory(rig, &lint.job), GIB);
    occupant.release();
    lint.finish();

    // AT-POL-02 item 1: a new Test job returns to the conservative static
    // reservation although its signature has confident learned statistics.
    occupant.finish();
    let l0 = rig.wait_decision(&next.job, "admit", "fallback_l0");
    assert_eq!(l0["fallback_reason"], "under_prediction_critical");
    assert_eq!(l0["signature"], keys.test.as_str());
    assert_eq!(l0["reservation_memory_after_bytes"], GIB);
    assert_eq!(memory(rig, &next.job), GIB);
    assert_eq!(rig.permit(&next.job)["cpu"], 1000);
    let test = rig.stats(&keys.test);
    assert!(test["confidence"].as_f64().unwrap() >= 0.6, "{test}");
    assert_ne!(test["p95_peak_rss_bytes"], GIB);
    next.finish();
}
