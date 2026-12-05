//! POL-011 item 1 and POL-012 item 1 through built `arcctl exec` and the
//! injected-sample daemon, with the SRS 11.6 Safety Envelope for
//! exploration. Every exploration, refusal and budget row is read directly.
use crate::coordination;
use crate::policy_daemon::eventually;
use crate::rig::{splitmix, Rig, BUILD, TEST};
use serde_json::{json, Value};

const SEED: u64 = 0x5EED_0000_0000_0042;
/// The 600 s `adaptive_interval_ms` of the rate-limit phase.
const SLOW: u64 = 600_000;

fn row_of<'a>(rows: &'a [Value], job: &Value) -> Option<&'a Value> {
    rows.iter().find(|r| r["job_id"] == job["id"])
}

fn of(row: &Value, prefix: &str) -> bool {
    row["signature"]
        .as_str()
        .is_some_and(|s| s.starts_with(prefix))
}

/// The explicit tuning: one sample gives confidence 1.0 (above both 0.5
/// thresholds), a budget of two explorations per signature.
fn tuning(interval_ms: u64, hysteresis: u32) -> Value {
    json!({"min_samples": 1, "confidence_threshold": 0.5, "hysteresis_count": hysteresis,
           "adaptive_interval_ms": interval_ms, "regression_window_jobs": 1,
           "exploration_budget": 2, "exploration_seed": SEED,
           "exploration_confidence_threshold": 0.5})
}

/// R-013 / SRS 11.6 for exploration under a 600 s interval, each rule on
/// its own: (a) the Test admission right after `window_grown` is not
/// explored although it is otherwise eligible (confidence 1.0, budget 2,
/// Normal); (b) a Build signature that never changed explores once, and its
/// next job inside the interval is not explored and records nothing.
fn rate_limited(rig: &Rig) {
    // Low confidence: no sample yet, so neither first job explores. In one
    // Meter cycle: a clean Test run (it grows the Test window) and a failed
    // (neutral) Build run (confident, but the Build window never changes).
    let trained = rig.train_together(&[("test", 0), ("build", 1)]);
    let first = &trained[0];
    assert!(rig.explorations().is_empty(), "{:?}", rig.explorations());
    let grown = rig.window();
    assert_eq!(
        (&grown["window"], &grown["l0_bound"], &grown["last_reason"]),
        (&json!(2), &json!(4), &json!("window_grown")),
        "{grown}"
    );
    assert!(rig
        .decisions(&first["id"])
        .iter()
        .all(|d| d[1] != "exploration"));
    // (a) The window changed inside the interval: not explored.
    let next = rig.finish(rig.launch(), 0);
    assert!(rig.explorations().is_empty(), "{:?}", rig.explorations());
    assert!(rig
        .decisions(&next["id"])
        .iter()
        .all(|d| d[1] != "exploration" && d[2]["exploration_budget_before"].is_null()));
    assert!(rig.audits("exploration").is_empty());

    // (b) The Build window never changed and nothing explored it yet.
    let build = rig.window_of(BUILD);
    assert_eq!(
        (&build["window"], &build["last_reason"]),
        (&json!(1), &Value::Null),
        "{build}"
    );
    let explored_launch = rig.launch_task("build");
    let explored = rig.running(&explored_launch);
    let rows = rig.explorations();
    let row = row_of(&rows, &explored).expect("a Build exploration");
    assert!(of(row, BUILD), "{row}");
    assert_eq!(
        (
            &row["outcome"],
            &row["base"],
            &row["chosen"],
            &row["l0_bound"],
            &row["budget_before"],
            &row["budget_after"]
        ),
        (
            &json!("explored"),
            &json!(1),
            &json!(2),
            &json!(2),
            &json!(2),
            &json!(1)
        ),
        "{row}"
    );
    let second_launch = rig.launch_task("build");
    let second_id = rig.until(&second_launch, "the next Build job", |_| true)["id"].clone();
    // Its first recorded decision: a class-window wait, nothing explored.
    let decided = eventually(
        "the next Build job's first decision",
        || rig.decisions(&second_id),
        |rows| !rows.is_empty(),
    );
    assert_eq!(
        (&decided[0][0], &decided[0][1]),
        (&json!("wait"), &json!("class_window")),
        "{decided:?}"
    );
    assert!(row_of(&rig.explorations(), &json!({"id": second_id})).is_none());
    rig.release(&explored, 0);
    assert_eq!(explored_launch.wait().code(), Some(0));
    let second = rig.finish(second_launch, 0);
    let rows = rig.explorations();
    assert!(row_of(&rows, &second).is_none(), "{rows:?}");
    assert!(rig
        .decisions(&second["id"])
        .iter()
        .all(|d| d[1] != "exploration"));
    assert_eq!(rig.audits("exploration").len(), 1);
    // No two explorations of one signature inside one interval.
    for prefix in [TEST, BUILD] {
        let times: Vec<u64> = rows
            .iter()
            .filter(|r| of(r, prefix) && r["outcome"] == "explored")
            .map(|r| r["decided_at"].as_u64().unwrap())
            .collect();
        assert!(
            times.windows(2).all(|t| t[1] - t[0] >= SLOW),
            "{prefix}: {times:?}"
        );
    }
}

/// POL-011 item 1 and POL-012 item 1, with the Safety Envelope for
/// exploration: a job of a signature with no confident samples explores
/// nothing (low confidence never raises concurrency); one clean sampled run
/// grows the learned Test window to 2, and under a 600 s interval nothing
/// explores inside it ([`rate_limited`]). After a restart with a 1 ms
/// interval (no further step: hysteresis 100), the next admission
/// explores one step from 2 inside `[1, L0]` under Normal pressure, chosen
/// by the seeded SplitMix64 generator (the stored state replays), and the
/// next one explores the generator's next choice; the spent budget refuses
/// with `budget_exhausted` (audited); Warning refuses and is audited; under
/// Critical the queued job waits on memory pressure with no exploration
/// while the running job keeps running; that job's failure-rate regression
/// returns the window to static L0 with its `fallback_reason`, and the held
/// job is then admitted at L0 with no exploration; with `learning.enabled`
/// OFF nothing is explored, recorded or versioned. No job is terminated.
#[test]
fn pol_011_explores_one_seeded_step_inside_the_safe_region_until_the_pol_012_budget_is_spent() {
    let _serial = coordination::serial();
    let mut rig = Rig::start(tuning(SLOW, 1), "4000");
    rate_limited(&rig);
    rig.restart(tuning(1, 100));
    assert_eq!(rig.window()["window"], 2);

    // Normal pressure, confidence 1.0 > 0.5: one seeded step from 2.
    let mut state = SEED;
    let pick = |state: &mut u64| [1u64, 3][(splitmix(state) % 2) as usize];
    let expected = pick(&mut state);
    let explored = rig.finish(rig.launch(), 0);
    let rows = rig.explorations();
    let row = row_of(&rows, &explored).expect("an exploration row");
    assert_eq!(
        (
            &row["outcome"],
            &row["base"],
            &row["chosen"],
            &row["l0_bound"],
            &row["budget_before"],
            &row["budget_after"],
            &row["pressure"],
            &row["confidence"]
        ),
        (
            &json!("explored"),
            &json!(2),
            &json!(expected),
            &json!(4),
            &json!(2),
            &json!(1),
            &json!("normal"),
            &json!(1000)
        ),
        "{row}"
    );
    assert_eq!(
        row["seed_state"],
        format!("{state:016x}"),
        "replayable state"
    );
    let audit = rig
        .audits("exploration")
        .pop()
        .expect("an exploration audit");
    let evidence = &audit["evidence"];
    assert_eq!(
        (
            &evidence["window_before"],
            &evidence["window_after"],
            &evidence["exploration_budget_before"],
            &evidence["exploration_budget_after"],
            &evidence["policy_version"]
        ),
        (
            &json!(2),
            &json!(expected),
            &json!(2),
            &json!(1),
            &json!("arc-l1-learning-v1")
        )
    );
    assert!(rig
        .decisions(&explored["id"])
        .iter()
        .any(|d| d[0] == "admit"
            && d[2]["window_after"] == expected
            && d[2]["exploration_budget_after"] == 1));

    // The next job explores again (1 ms interval): the generator's next
    // choice, the last of the budget.
    let second = rig.finish(rig.launch(), 0);
    let expected_second = pick(&mut state);
    let rows = rig.explorations();
    let row = row_of(&rows, &second).expect("the second exploration");
    assert_eq!(
        (
            &row["outcome"],
            &row["chosen"],
            &row["budget_before"],
            &row["budget_after"]
        ),
        (
            &json!("explored"),
            &json!(expected_second),
            &json!(1),
            &json!(0)
        )
    );
    assert_eq!(row["seed_state"], format!("{state:016x}"));

    // POL-012 item 1: the spent budget refuses, audited as budget_exhausted.
    let spent = rig.finish(rig.launch(), 0);
    let rows = rig.explorations();
    let row = row_of(&rows, &spent).expect("a budget refusal");
    assert_eq!(
        (
            &row["outcome"],
            &row["refused_reason"],
            &row["chosen"],
            &row["budget_after"]
        ),
        (
            &json!("budget_exhausted"),
            &json!("budget_exhausted"),
            &Value::Null,
            &json!(0)
        )
    );
    let exhausted = rig.audits("budget_exhausted");
    assert_eq!(exhausted.len(), 1, "{exhausted:?}");
    assert_eq!(
        (
            &exhausted[0]["evidence"]["exploration_budget_before"],
            &exhausted[0]["evidence"]["window_after"]
        ),
        (&json!(0), &json!(2))
    );
    let tests: Vec<&Value> = rows.iter().filter(|r| of(r, TEST)).collect();
    assert_eq!(
        tests.iter().filter(|r| r["outcome"] == "explored").count(),
        2,
        "the budget bounds every exploration"
    );
    for row in tests {
        let chosen = row["chosen"].as_u64();
        assert!(
            chosen.is_none_or(|c| (1..=4).contains(&c) && c.abs_diff(2) == 1),
            "{row}"
        );
    }

    // Warning refuses (audited) before the budget; the job runs on the
    // learned window.
    rig.pressure("Warning");
    let warned_launch = rig.launch();
    let warned = rig.running(&warned_launch);
    let rows = rig.explorations();
    let refused = row_of(&rows, &warned).expect("a refusal row");
    assert_eq!(
        (
            &refused["outcome"],
            &refused["refused_reason"],
            &refused["chosen"],
            &refused["budget_before"],
            &refused["budget_after"]
        ),
        (
            &json!("refused"),
            &json!("pressure_warning"),
            &Value::Null,
            &json!(0),
            &json!(0)
        )
    );
    assert_eq!(
        rig.audits("exploration").len(),
        4,
        "Build's, then three Test"
    );

    // Critical: the queued job waits on memory pressure and is never
    // explored; the running job is not terminated.
    rig.pressure("Critical");
    let held = rig.launch();
    let held_id = rig.until(&held, "the Critical job registered", |_| true)["id"].clone();
    rig.decided(&held_id, "wait", "memory_pressure");
    assert!(row_of(&rig.explorations(), &json!({"id": held_id})).is_none());
    assert_eq!(rig.sampled(&warned_launch)["state"], "RUNNING");

    // Anomaly: the running job fails after a sample; the learned window
    // regresses and returns to static L0 with its fallback_reason.
    rig.release(&warned, 1);
    assert_eq!(warned_launch.wait().code(), Some(1));
    rig.finalized(&warned["id"]);
    let fallen = rig.window();
    assert_eq!(
        (&fallen["window"], &fallen["fallback_reason"]),
        (&json!(1), &json!("failure_rate_regression")),
        "{fallen}"
    );
    // Normal again: the held job is admitted at static L0 and nothing
    // explores in fallback.
    let before = rig.explorations().len();
    rig.daemon().set_pressure("Normal");
    let after_anomaly = rig.running(&held);
    rig.release(&after_anomaly, 0);
    assert_eq!(held.wait().code(), Some(0));
    assert_eq!(
        rig.explorations().len(),
        before,
        "no exploration in fallback"
    );
    assert!(rig
        .decisions(&after_anomaly["id"])
        .iter()
        .any(|d| d[0] == "admit"
            && d[1] == "fallback_l0"
            && d[2]["fallback_reason"] == "failure_rate_regression"));

    // learning.enabled OFF freezes exploration, versions, windows and
    // audits, also for the Build signature, which would otherwise explore
    // (rested, confident, Normal, one exploration left).
    rig.switch("learning.enabled", "off");
    let snapshot = || {
        (
            rig.explorations(),
            rig.versions(),
            rig.window(),
            rig.window_of(BUILD),
            rig.audits("exploration").len(),
        )
    };
    let frozen = snapshot();
    for off in rig.train_together(&[("test", 0), ("build", 0)]) {
        assert!(rig
            .decisions(&off["id"])
            .iter()
            .any(|d| d[0] == "admit" && d[1] == "learning_disabled"));
    }
    assert_eq!(snapshot(), frozen);
    // No learned decision terminated a job: every one exited as released.
    let states: Vec<Value> = rig.jobs().iter().map(|j| j["state"].clone()).collect();
    assert_eq!(
        states.iter().filter(|s| *s == "FAILED").count(),
        2,
        "the two failed samples: {states:?}"
    );
    assert!(
        states.iter().all(|s| s == "SUCCEEDED" || s == "FAILED"),
        "{states:?}"
    );
}
