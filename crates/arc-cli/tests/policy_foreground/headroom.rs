//! POL-008 item 1 and its §11.6 safety envelope on the user's path: the
//! headroom kept for verified foreground work is adjusted from recorded
//! foreground queue waits (verified foreground `arcctl exec` jobs in a real
//! terminal) and the pressure of running-job samples (the injected native
//! pressure is the only injected input). Thresholds, steps, bounds and
//! intervals are set only through `ARC_POLICY_TUNING_FILE`.
use super::{
    rig::{eventually, Rig, Spawn},
    terminal::Terminal,
};
use crate::policy_daemon::Mode;
use serde_json::{json, Value};

fn rig(min_samples: u32, step: u32, bound: u32, interval_ms: u64) -> Rig {
    Rig::start(
        Mode::Pressure,
        &json!({
            "foreground_min_samples": min_samples,
            "foreground_step_permille": step,
            "foreground_bound_permille": bound,
            "foreground_interval_ms": interval_ms,
        }),
        &[],
    )
}

fn foreground<'a>(verb: &'a str, project: &'a str) -> Spawn<'a> {
    Spawn::new(verb, project).terminal(Terminal::Foreground)
}

fn wait_headroom_rows(rig: &Rig, count: usize) -> Vec<Value> {
    eventually(
        &format!("{count} headroom audit rows"),
        || rig.headroom_audits(),
        |rows| rows.len() >= count,
    )
}

/// Low confidence never moves the headroom; once confident it grows by one
/// step, audited with its evidence, and not again inside the interval. The
/// two verified foreground jobs (a Lint and a Typecheck, one class window
/// each) run at once, so one Meter cycle samples both; their waits are
/// folded one at a time as each completes.
#[test]
fn the_foreground_headroom_grows_one_step_per_interval_and_never_on_low_confidence() {
    let _serial = crate::coordination::serial();
    let mut rig = rig(2, 100, 200, 3_600_000);
    // Warning before anything runs: every running sample carries it.
    rig.daemon.set_pressure("Warning");
    let first = rig.spawn(foreground("clippy", "fg"));
    let second = rig.spawn(Spawn::typecheck("fg").terminal(Terminal::Foreground));
    rig.wait_sampled(&first);
    rig.wait_sampled(&second);
    assert_eq!(rig.signal(&first.job), "foreground");
    assert_eq!(rig.signal(&second.job), "foreground");
    first.release();
    let first = first.finish();
    rig.wait_terminal(&first);

    // One recorded wait is below the minimum: Warning moves nothing.
    let state = eventually(
        "one recorded foreground wait and a Warning sample folded",
        || rig.foreground(),
        |state| state["sample_count"] == json!(1) && state["pressure"] == "warning",
    );
    assert_eq!(state["headroom_permille"], 0);
    assert_eq!(state["confidence_permille"], 500);
    assert!(rig.headroom_audits().is_empty());

    // A holder keeps a job running (and sampled) after the step.
    let holder = rig.spawn(Spawn::new("test", "hold"));
    rig.wait_permit(&holder.job);

    // The second foreground wait makes it confident: one step up.
    second.release();
    let second = second.finish();
    rig.wait_terminal(&second);
    let rows = wait_headroom_rows(&rig, 1);
    assert_eq!(rows[0]["reason"], "foreground_headroom_raised");
    let evidence = &rows[0]["evidence"];
    assert_eq!(evidence["headroom_before_permille"], 0, "{evidence}");
    assert_eq!(evidence["headroom_after_permille"], 100);
    assert_eq!(evidence["sample_count"], 2);
    assert_eq!(evidence["confidence_permille"], 1000);
    assert_eq!(evidence["pressure"], "warning");
    assert_eq!(evidence["policy_version"], "arc-l1-learning-v1");
    assert!(evidence["foreground_wait_ms"].is_u64());

    // A later Warning sample inside the interval: no second step.
    let state = rig.wait_sample_after_step("warning");
    assert_eq!(state["headroom_permille"], 100);
    assert_eq!(rig.headroom_audits().len(), 1);
    assert_eq!(rig.rows("SELECT * FROM policy_foreground_state").len(), 1);
    assert_eq!(rig.permit(&holder.job)["state"], "ACTIVE");
    holder.release();
    holder.finish();
}

/// With the headroom kept, an unverified job that would fit waits while a
/// verified foreground job is admitted on its own reservation; the headroom
/// stays at its L0 bound after a later Critical sample; under Critical
/// pressure nothing is admitted and no running job is signalled. A
/// foreground job that then waited longer than at the last step returns it
/// to L0 with `foreground_wait_regression`. With `learning.enabled` OFF no
/// later sample or wait changes the stored state or audits anything.
///
/// Three Meter cycles carry it: the first samples the training job (and the
/// holder), the Critical one samples the holder and the job that waited,
/// and the Normal one, taken with learning OFF, samples the holder again.
/// The holder is a verified foreground Test, so its completion after that
/// is a foreground wait that learning OFF must not fold.
#[test]
fn the_kept_headroom_serves_foreground_work_inside_its_bound_falls_back_on_a_wait_regression_and_freezes_with_learning_off(
) {
    let _serial = crate::coordination::serial();
    // One step (300 permille) is larger than the bound (200): clamped.
    let mut rig = rig(1, 300, 200, 1);
    rig.daemon.set_pressure("Warning");
    let holder = rig.spawn(foreground("test", "hold"));
    let first = rig.spawn(foreground("clippy", "fg"));
    rig.wait_sampled(&first);
    first.release();
    let first = first.finish();
    rig.wait_terminal(&first);
    let rows = wait_headroom_rows(&rig, 1);
    assert_eq!(rows[0]["reason"], "foreground_headroom_raised");
    assert_eq!(rows[0]["evidence"]["headroom_before_permille"], 0);
    assert_eq!(rows[0]["evidence"]["headroom_after_permille"], 200);

    // 200 permille of the 2-core budget is kept: an unverified Lint beside
    // the running Test waits on the CPU budget; a verified one runs.
    let unverified = rig.spawn(Spawn::new("clippy", "bg").unheld());
    rig.wait_decision(&unverified.job, "wait", "cpu_budget");
    let served = rig.spawn(foreground("clippy", "fg2"));
    rig.wait_permit(&served.job);
    assert!(rig.permit(&unverified.job).is_null());
    assert_eq!(rig.entry_state(&unverified.job), "QUEUED");
    assert_eq!(rig.permit(&served.job)["cpu"], 1_000, "own reservation");

    // Another verified foreground Lint queues for the Lint window and runs
    // once the served job ends: it waited, and the served one did not.
    let waited = rig.spawn(foreground("clippy", "fg3"));
    rig.wait_queued(&waited.job);
    served.release();
    served.finish();
    rig.wait_permit(&waited.job);
    assert!(rig.permit(&unverified.job).is_null());
    // The served job started at once: its wait, if folded, is no
    // regression, and the bound headroom stays.
    assert_eq!(rig.headroom_audits().len(), 1);

    // A later Critical sample (a raise signal), past the 1 ms interval:
    // still at the bound.
    rig.daemon.set_pressure("Critical");
    let state = rig.wait_sample_after_step("critical");
    assert_eq!(state["headroom_permille"], 200, "{state}");
    assert_eq!(state["headroom_bound_permille"], 200);
    let rows_now = rig.headroom_audits();
    assert_eq!(rows_now.len(), 1, "{rows_now:?}");
    rig.wait_sampled(&waited);

    // Critical: a verified foreground job is held like any other, and no
    // running job is signalled.
    let late = rig.spawn(foreground("build", "fg4"));
    rig.wait_decision(&late.job, "wait", "memory_pressure");
    assert!(rig.permit(&late.job).is_null());
    assert_eq!(rig.job_state(&holder.job), "RUNNING");
    assert_eq!(rig.job_state(&waited.job), "RUNNING");

    // The Lint that waited for the Lint window: its grown wait returns the
    // headroom to L0.
    waited.release();
    let waited = waited.finish();
    rig.wait_terminal(&waited);
    let rows = wait_headroom_rows(&rig, 2);
    assert_eq!(rows[1]["reason"], "fallback_l0", "{rows:?}");
    let evidence = &rows[1]["evidence"];
    assert_eq!(evidence["fallback_reason"], "foreground_wait_regression");
    assert_eq!(evidence["headroom_before_permille"], 200);
    assert_eq!(evidence["headroom_after_permille"], 0);
    assert!(evidence["foreground_wait_ms"].as_u64().unwrap() > 0);
    let state = rig.foreground();
    assert_eq!(state["headroom_permille"], 0);
    assert_eq!(state["fallback_reason"], "foreground_wait_regression");

    // learning.enabled OFF: samples and waits are not folded.
    rig.switch("learning.enabled", false);
    let frozen = rig.foreground();
    let audits = rig.audits().len();
    // Any folded sample (Normal or not) would change the stored state:
    // the running foreground holder is sampled again with learning OFF,
    // then its verified foreground wait completes.
    rig.daemon.set_pressure("Normal");
    rig.wait_sampled_again(&holder);
    holder.release();
    let off = holder.finish();
    rig.wait_terminal(&off);
    assert_eq!(rig.signal(&off), "foreground");
    assert_eq!(rig.foreground(), frozen);
    assert_eq!(rig.audits().len(), audits);

    // The held Build runs once Normal is observed and the budget is free.
    late.release();
    late.finish();
    unverified.finish();
}
