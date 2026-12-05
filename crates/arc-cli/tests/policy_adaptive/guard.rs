//! CLI admission checks for the failure-rate and swap-growth regressions.

use crate::{
    policy_daemon::eventually,
    rig::{Launch, Rig},
    BUILD, LINT, MIB,
};
use serde_json::Value;

/// Read the active permit and its first TRF-016 raise from the same snapshot.
/// A raise changes only memory, so CPU still comes from the permit.
fn active_grant_reservation(rig: &Rig, id: &Value) -> Value {
    rig.rows(&format!(
        "SELECT p.cpu_millis_est AS cpu,
                    CASE WHEN raised.rowid IS NULL THEN p.memory_bytes_est
                         ELSE json_extract(raised.learned_evidence_json,
                                           '$.reservation_memory_before_bytes') END AS memory
             FROM permits p
             LEFT JOIN policy_decisions raised ON raised.rowid = (
                 SELECT rowid FROM policy_decisions
                 WHERE job_id=p.job_id AND permit_generation=p.generation
                   AND decision='preserve' AND reason_code='reservation_raised'
                 ORDER BY rowid LIMIT 1
             )
             WHERE p.job_id='{}' AND p.state='ACTIVE'",
        id.as_str().unwrap()
    ))
    .pop()
    .unwrap_or(Value::Null)
}

/// Occupy both real slots in the grown window and verify the second grant
/// uses a confident learned reservation before triggering the regression.
pub(super) fn launch_candidate(rig: &Rig, task: &str, static_memory_bytes: u64) -> Launch {
    let command = ["gradle", task];
    let [first, second] = [rig.launch(&command), rig.launch(&command)];
    let [first_job, second_job] = rig.together(
        [&first, &second],
        "both pre-regression slots RUNNING with permits",
        |_, job| job["state"] == "RUNNING" && job["active_permit"] == 1,
    );
    let grants = rig.rows(&format!(
        "SELECT job_id AS id FROM policy_decisions
         WHERE job_id IN ('{}','{}') AND decision='admit'
         GROUP BY job_id ORDER BY min(rowid)",
        first_job["id"].as_str().unwrap(),
        second_job["id"].as_str().unwrap()
    ));
    assert_eq!(grants.len(), 2, "{grants:?}");
    let first_uses_extra_slot = grants[1]["id"] == first_job["id"];
    let (holder, held, candidate, granted) = if first_uses_extra_slot {
        (second, second_job, first, first_job)
    } else {
        (first, first_job, second, second_job)
    };
    assert!(
        active_grant_reservation(rig, &held["id"]).is_object(),
        "{held}"
    );
    assert_learned_admission(rig, &granted, static_memory_bytes);
    rig.release_sample(&held, 0, 0);
    assert_eq!(holder.wait().code(), Some(0));
    candidate
}

fn assert_learned_admission(rig: &Rig, job: &Value, static_memory_bytes: u64) {
    let id = &job["id"];
    let permit = active_grant_reservation(rig, id);
    assert!(permit.is_object(), "missing active permit for {id}");
    let decisions = rig.decisions(id);
    let admit = decisions
        .iter()
        .find(|d| d[0] == "admit" && d[1] == "learned_estimate")
        .unwrap_or_else(|| panic!("missing learned admission for {id}: {decisions:?}"));
    let evidence = &admit[2];
    let memory = evidence["reservation_memory_after_bytes"].as_u64().unwrap();
    assert_eq!(
        evidence["reservation_memory_before_bytes"],
        static_memory_bytes
    );
    assert!(memory < static_memory_bytes, "{admit}");
    assert_eq!(evidence["p95_memory_bytes"], memory);
    assert_eq!(evidence["window_before"], 1, "{admit}");
    assert_eq!(evidence["window_after"], 2, "{admit}");
    assert!(
        evidence["confidence_permille"].as_u64() >= Some(600),
        "{admit}"
    );
    assert_eq!(permit["memory"], memory);
    assert_eq!(permit["cpu"], evidence["reservation_cpu_after_millis"]);
}

fn assert_fallback_grant(
    rig: &Rig,
    id: &Value,
    signature: &Value,
    reason: &str,
    static_cpu_millis: u64,
    static_memory_bytes: u64,
    check_full_l0: bool,
) {
    let decisions = rig.decisions(id);
    let admit = decisions
        .iter()
        .find(|d| d[0] == "admit" && d[2]["fallback_reason"] == reason)
        .unwrap_or_else(|| panic!("missing fallback admission for {id}: {decisions:?}"));
    assert_fallback_evidence(&admit[2], signature, reason);
    let permit = active_grant_reservation(rig, id);
    assert!(
        permit.is_object(),
        "missing active permit for {id}: {admit}"
    );
    if check_full_l0 {
        assert_eq!(admit[1], "fallback_l0", "{id}: {admit}");
        assert_eq!(permit["cpu"], static_cpu_millis, "{id}: {permit}");
        assert_eq!(permit["memory"], static_memory_bytes, "{id}: {permit}");
    }
}

fn assert_fallback_evidence(evidence: &Value, signature: &Value, reason: &str) {
    assert_eq!(&evidence["signature"], signature);
    assert_eq!(evidence["fallback_reason"], reason);
    assert_eq!(evidence["window_before"], 2);
    assert_eq!(evidence["window_after"], 1);
}

/// The next same-signature contender waits at the static window of one
/// after each anomaly, then receives a permit when the holder exits.
pub(super) fn assert_static_window_grants_after_anomalies(rig: &Rig, check_full_l0: bool) {
    let learning = rig.daemon.json(&["policy", "learning"]);
    let cases = [
        ("lint", LINT, "failure_rate_regression", 1_000, 1024 * MIB),
        ("build", BUILD, "swap_growth_regression", 2_000, 2048 * MIB),
    ];
    let holders = cases.map(|(task, ..)| rig.launch(&["gradle", task]));
    // Start both holders before queuing a contender at the head of the queue.
    // Two Lint reservations fit beside one Build, and both Lint jobs exit
    // before the second Build is queued so its static reservations also fit.
    let held = rig.together(
        holders.each_ref(),
        "the first post-regression jobs RUNNING with permits",
        |_, job| job["state"] == "RUNNING" && job["active_permit"] == 1,
    );
    for ((case, holder), held) in cases.into_iter().zip(holders).zip(held) {
        let (task, prefix, reason, static_cpu_millis, static_memory_bytes) = case;
        let signature = &rig.window(prefix).unwrap()["signature"];
        let stats = learning["signatures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|stats| &stats["signature"] == signature)
            .unwrap_or_else(|| panic!("missing learned model for {signature}"));
        assert!(
            stats["confidence_permille"].as_u64().unwrap() >= 600,
            "{stats}"
        );
        assert!(
            stats["p95_peak_rss_bytes"].as_u64().unwrap() < static_memory_bytes,
            "{stats}"
        );

        let assert_grant = |id: &Value| {
            assert_fallback_grant(
                rig,
                id,
                signature,
                reason,
                static_cpu_millis,
                static_memory_bytes,
                check_full_l0,
            );
        };
        assert_grant(&held["id"]);

        let contender = rig.launch(&["gradle", task]);
        let queued = rig.until(
            &contender,
            "the second post-regression job registered",
            |_| true,
        );
        let id = &queued["id"];
        let decision = eventually(
            "the contender's grant or window or budget decision",
            || {
                rig.decisions(id).into_iter().find(|d| {
                    d[0] == "admit"
                        || matches!(
                            d[1].as_str(),
                            Some("class_window" | "window_shrunk" | "cpu_budget" | "memory_budget")
                        )
                })
            },
            Option::is_some,
        )
        .unwrap();
        assert_eq!(decision[0], "wait", "{decision}");
        assert_eq!(decision[1], "class_window", "{decision}");
        assert_fallback_evidence(&decision[2], signature, reason);
        assert!(active_grant_reservation(rig, id).is_null(), "{decision}");

        rig.release(&holder, 0);
        assert_eq!(holder.wait().code(), Some(0));
        rig.until(&contender, "the contender RUNNING after release", |job| {
            job["state"] == "RUNNING"
        });
        assert_grant(id);
        rig.release(&contender, 0);
        assert_eq!(contender.wait().code(), Some(0));
    }
}
