//! TRF-022 item 1 on the user's path: a short job passes the aged waiting
//! Build only when its expected completion fits before the Build's earliest
//! start, computed from the running job's expected completion. The
//! expected duration is the learned P95 when confidence allows, else the
//! static class estimate (tuned through `ARC_POLICY_TUNING_FILE`).
use super::rig::{eventually, Rig, Spawn};
use crate::policy_daemon::Mode;
use serde_json::{json, Value};

/// Static estimates: a running Test is expected for 12 h, a Lint for 1 h,
/// so a static Lint fits before the waiting Build's start and only its
/// static basis refuses it. One recorded job (confidence 1/2) makes a
/// signature confident.
const STATIC_TEST_MS: u64 = 12 * 60 * 60 * 1000;
const STATIC_LINT_MS: u64 = 60 * 60 * 1000;

fn tuning() -> Value {
    json!({
        "static_test_duration_ms": STATIC_TEST_MS,
        "static_lint_duration_ms": STATIC_LINT_MS,
        "backfill_confidence_threshold": 0.5,
    })
}

fn recorded_duration(rig: &Rig, job: &str) -> u64 {
    eventually(
        &format!("the recorded duration of {job}"),
        || {
            rig.scalar(&format!(
                "SELECT json_extract(state_json,'$.duration_ms') FROM policy_states
                 WHERE key='policy.learning.terminal-duration.{job}'"
            ))
            .as_u64()
        },
        Option::is_some,
    )
    .unwrap()
}

/// The backfill evidence of candidate `job`: its first decision with
/// evidence must be a wait, and it stays queued.
fn refused_wait(rig: &Rig, job: &str) -> Value {
    let (kind, _, evidence) = eventually(
        "the candidate's backfill evidence",
        || {
            rig.decisions(job)
                .into_iter()
                .find(|(_, _, evidence)| evidence.is_object())
        },
        Option::is_some,
    )
    .unwrap();
    assert_eq!(kind, "wait", "{evidence}");
    assert_eq!(rig.entry_state(job), "QUEUED");
    evidence
}

/// The size-based backfill (TRF-013 item 5) passes the waiting Build twice;
/// at its aged turn a Lint and a Typecheck of confident signatures, whose
/// learned P95s complete before the running Test's expected end, are
/// admitted with `expected_time_backfill` and both times. A Lint of a
/// signature with no learned sample uses the static 1 h estimate, which ends
/// before the Build's start, yet a static basis never passes the aged turn:
/// it waits, its wait row records both times, and it runs only after the
/// Build. Once the Test ends, the learned Typecheck alone delays the Build:
/// a confident learned Lint whose P95 (longer than the Typecheck's) ends
/// after that start waits too, so the fit, not only the basis, decides.
/// Every job runs once to its normal end.
#[test]
fn a_short_job_is_backfilled_only_when_its_expected_completion_fits_before_the_waiting_start() {
    let _serial = crate::coordination::serial();
    let mut rig = Rig::start(Mode::Production, &tuning(), &[]);
    // Training barrier: the trained Lint's run contains the learned
    // Typecheck's whole run, so its recorded duration is strictly longer.
    let outer = rig.spawn(Spawn::new("clippy", "trained"));
    rig.wait_ready(&outer);
    let learned = rig.run_sampled(Spawn::typecheck("learned"));
    rig.wait_sampled(&outer);
    outer.release();
    let trained = outer.finish();
    rig.wait_terminal(&trained);
    let (check_p95, lint_p95) = (
        recorded_duration(&rig, &learned),
        recorded_duration(&rig, &trained),
    );
    assert!(check_p95 < lint_p95, "{check_p95} < {lint_p95}");
    eventually(
        "the trained Lint statistics",
        || rig.rows("SELECT sample_count FROM policy_learning_stats WHERE job_class='LINT'"),
        |rows| rows == &[json!({"sample_count": 1})],
    );

    let holder = rig.spawn(Spawn::new("test", "hold"));
    let held_at = rig.wait_permit(&holder.job)["reserved_at"]
        .as_u64()
        .unwrap();
    let waiting = rig.spawn(Spawn::new("build", "wait"));
    rig.wait_decision(&waiting.job, "wait", "cpu_budget");
    for project in ["c", "d"] {
        let short = rig.spawn(Spawn::new("clippy", project).unheld()).finish();
        assert!(
            rig.admits(&short).iter().any(|r| r == "backfill"),
            "{project}"
        );
        assert_eq!(rig.entry_state(&waiting.job), "QUEUED");
    }

    // Aged turn: the learned P95 of the trained signature fits.
    let start = held_at + STATIC_TEST_MS;
    let fit = rig.spawn(Spawn::new("clippy", "trained").unheld());
    let evidence = rig.wait_decision(&fit.job, "admit", "expected_time_backfill");
    let fit = fit.finish();
    assert_eq!(evidence["estimate_basis"], "learned", "{evidence}");
    assert_eq!(evidence["expected_duration_ms"], lint_p95, "{evidence}");
    assert_eq!(evidence["waiting_start_at_ms"], start, "{evidence}");
    let completion = evidence["expected_completion_at_ms"].as_u64().unwrap();
    assert!(
        completion <= start && completion - lint_p95 >= held_at,
        "{evidence}"
    );
    assert_eq!(evidence["sample_count"], 1);
    assert_eq!(evidence["confidence_permille"], 500);
    assert_eq!(rig.permit(&fit)["state"], "RELEASED");
    assert_eq!(rig.entry_state(&waiting.job), "QUEUED");

    // No learned sample: the static estimate fits, but its basis waits.
    let late = rig.spawn(Spawn::new("clippy", "untrained"));
    let refused = refused_wait(&rig, &late.job);
    assert_eq!(refused["estimate_basis"], "static", "{refused}");
    assert_eq!(refused["expected_duration_ms"], STATIC_LINT_MS);
    assert_eq!(refused["waiting_start_at_ms"], start);
    assert!(refused["expected_completion_at_ms"].as_u64().unwrap() <= start);
    assert_eq!(refused["sample_count"], 0);
    assert!(rig.permit(&late.job).is_null());

    // The learned Typecheck fits as well and keeps running.
    let check = rig.spawn(Spawn::typecheck("learned"));
    let evidence = rig.wait_decision(&check.job, "admit", "expected_time_backfill");
    assert_eq!(evidence["estimate_basis"], "learned", "{evidence}");
    assert_eq!(evidence["expected_duration_ms"], check_p95, "{evidence}");
    assert_eq!(evidence["waiting_start_at_ms"], start, "{evidence}");
    let check_at = rig.wait_permit(&check.job)["reserved_at"].as_u64().unwrap();

    // The Test ends: the Build's earliest start is now the later of now and
    // the Typecheck's start plus its learned P95, before which the trained
    // Lint's longer learned P95 cannot complete. It waits, learned.
    holder.release();
    let holder = holder.finish();
    eventually(
        "the Test's released permit",
        || rig.permit(&holder)["state"].clone(),
        |state| state == "RELEASED",
    );
    let long = rig.spawn(Spawn::new("clippy", "trained").unheld());
    let refused = refused_wait(&rig, &long.job);
    assert_eq!(refused["estimate_basis"], "learned", "{refused}");
    assert_eq!(refused["expected_duration_ms"], lint_p95, "{refused}");
    assert_eq!(refused["sample_count"], 1, "{refused}");
    assert_eq!(refused["confidence_permille"], 500, "{refused}");
    let completion = refused["expected_completion_at_ms"].as_u64().unwrap();
    let waiting_start = refused["waiting_start_at_ms"].as_u64().unwrap();
    assert_eq!(
        waiting_start,
        (check_at + check_p95).max(completion - lint_p95),
        "{refused}"
    );
    assert!(completion > waiting_start, "{refused}");
    assert!(rig.permit(&long.job).is_null());
    assert_eq!(rig.entry_state(&waiting.job), "QUEUED");

    // The Build starts when the Typecheck ends; the short jobs only after it.
    check.release();
    check.finish();
    rig.wait_permit(&waiting.job);
    for job in [&late.job, &long.job] {
        assert_eq!(rig.entry_state(job), "QUEUED");
        assert!(rig.permit(job).is_null());
    }
    waiting.release();
    waiting.finish();
    rig.wait_permit(&late.job);
    late.release();
    let late = late.finish();
    let long = long.finish();
    for job in [&late, &long] {
        assert!(!rig
            .admits(job)
            .iter()
            .any(|r| r == "expected_time_backfill"));
    }
    assert_eq!(rig.starts(), 10);
}
