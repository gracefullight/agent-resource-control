use super::*;
use arc_policy::{
    evaluator::{evaluate, MissingObservation},
    learning::ToolFamily,
    ObservationAvailability, ObservationProvider, PolicyMode,
};

fn signature(class: TrafficClass) -> WorkloadSignature {
    WorkloadSignature {
        class,
        tool_family: ToolFamily::Gradle,
        project_key: None,
        os_arch: "macos-aarch64".into(),
    }
}

fn effective() -> EffectivePolicy {
    let mut policy = None;
    MissingObservation.with_observation(&mut |input| policy = Some(evaluate(input)));
    let policy = policy.unwrap();
    assert_eq!(
        policy.observation.availability,
        ObservationAvailability::Missing
    );
    assert_eq!(policy.mode, PolicyMode::L0);
    policy
}

fn evidence(before: Option<u32>) -> LearnedEvidence {
    let mut evidence = LearnedEvidence::new(&signature(TrafficClass::Build).key());
    evidence.window_before = before;
    evidence
}

#[test]
fn static_proposals_keep_the_static_policy_and_its_existing_reasons() {
    let policy = Policy::default();
    let learned = compose(
        &policy,
        &signature(TrafficClass::Build),
        &effective(),
        Proposal::Static,
        Proposal::Static,
    );
    assert_eq!(learned, Learned::unchanged(&policy));
}

/// SRS 11.6: a learned window never exceeds its L0 bound or falls below 1,
/// whatever a provider proposes.
#[test]
fn a_learned_window_is_clamped_to_one_and_the_l0_bound() {
    let mut policy = Policy::default();
    policy.budget.cpu_millis = 4000;
    let class = TrafficClass::Build;
    for (proposed, expected) in [(0, 1), (1, 1), (2, 2), (9, 2)] {
        let learned = compose(
            &policy,
            &signature(class),
            &effective(),
            Proposal::Static,
            Proposal::Learned {
                value: proposed,
                evidence: evidence(Some(2)),
            },
        );
        assert_eq!(learned.policy.build.window, expected, "{proposed}");
        assert_eq!(learned.shrunk.is_some(), expected < 2, "{proposed}");
        assert_eq!(
            learned.admit.as_ref().map(|(reason, _)| *reason),
            (expected > 1).then_some(LearningReason::WindowGrown)
        );
    }
}

/// A proposal the static validation refuses (a reservation above the
/// budget) returns to the static policy with `invalid_learned_policy`.
#[test]
fn an_invalid_learned_reservation_falls_back_to_the_static_policy() {
    let policy = Policy::default();
    let too_large = Resources {
        cpu_millis: policy.build.reservation.cpu_millis,
        memory_bytes: policy.budget.memory_bytes + 1,
    };
    let learned = compose(
        &policy,
        &signature(TrafficClass::Build),
        &effective(),
        Proposal::Learned {
            value: too_large,
            evidence: evidence(None),
        },
        Proposal::Static,
    );
    assert_eq!(learned.policy, policy);
    let (reason, recorded) = learned.admit.expect("fallback recorded");
    assert_eq!(reason, LearningReason::FallbackL0);
    assert_eq!(
        recorded.fallback_reason,
        Some(FallbackReason::InvalidLearnedPolicy)
    );
}

/// POL-007 / SRS 11.6: a failure-rate or swap regression of the window
/// returns the class to static L0 (reservation and window). The grant is
/// `fallback_l0` with the exact `fallback_reason`, the window's before and
/// after values, and the rejected learned estimate (MTR-013, POL-004).
#[test]
fn a_window_regression_restores_the_static_reservation_and_window() {
    let policy = Policy::default();
    let class = TrafficClass::Build;
    let fixed = policy.build.reservation;
    let reservation = Resources {
        cpu_millis: fixed.cpu_millis / 2,
        memory_bytes: fixed.memory_bytes / 2,
    };
    for reason in [
        FallbackReason::FailureRateRegression,
        FallbackReason::SwapGrowthRegression,
    ] {
        let mut window = evidence(Some(2));
        window.window_after = Some(policy.build.window);
        window.fallback_reason = Some(reason);
        let mut estimate = evidence(None);
        estimate.sample_count = 4;
        estimate.confidence_permille = 900;
        estimate.p95_memory_bytes = Some(reservation.memory_bytes);
        estimate.estimate_cpu_millis = Some(reservation.cpu_millis);
        let learned = compose(
            &policy,
            &signature(class),
            &effective(),
            Proposal::Learned {
                value: reservation,
                evidence: estimate,
            },
            Proposal::Fallback { evidence: window },
        );
        assert_eq!(learned.policy, policy, "{reason:?}");
        let (admitted, recorded) = learned.admit.clone().expect("fallback grant recorded");
        assert_eq!(admitted, LearningReason::FallbackL0);
        assert_eq!(recorded.fallback_reason, Some(reason));
        assert_eq!(recorded.window_before, Some(2));
        assert_eq!(recorded.window_after, Some(policy.build.window));
        assert_eq!(recorded.p95_memory_bytes, Some(reservation.memory_bytes));
        assert_eq!(recorded.estimate_cpu_millis, Some(reservation.cpu_millis));
        assert_eq!(
            (
                recorded.reservation_memory_before_bytes,
                recorded.reservation_memory_after_bytes,
                recorded.reservation_cpu_before_millis,
                recorded.reservation_cpu_after_millis,
            ),
            (
                Some(fixed.memory_bytes),
                Some(fixed.memory_bytes),
                Some(fixed.cpu_millis),
                Some(fixed.cpu_millis),
            )
        );
        assert_eq!(learned.fallback.as_ref(), Some(&recorded));
    }
}

/// Critical underprediction takes precedence over a window regression: its
/// reason is recorded, and both static values are used.
#[test]
fn critical_underprediction_takes_precedence_over_a_window_regression() {
    let policy = Policy::default();
    let mut critical = evidence(None);
    critical.fallback_reason = Some(FallbackReason::UnderPredictionCritical);
    let mut window = evidence(Some(2));
    window.fallback_reason = Some(FallbackReason::SwapGrowthRegression);
    let learned = compose(
        &policy,
        &signature(TrafficClass::Build),
        &effective(),
        Proposal::Fallback { evidence: critical },
        Proposal::Fallback { evidence: window },
    );
    assert_eq!(learned.policy, policy);
    let (reason, recorded) = learned.admit.expect("fallback grant recorded");
    assert_eq!(reason, LearningReason::FallbackL0);
    assert_eq!(
        recorded.fallback_reason,
        Some(FallbackReason::UnderPredictionCritical)
    );
    assert_eq!(recorded.window_after, Some(policy.build.window));
}

/// MTR-013: a CPU or memory budget wait decided under a learned reservation
/// records that estimate's evidence. Other waits stay as before.
#[test]
fn a_budget_wait_under_a_learned_reservation_keeps_its_evidence() {
    let mut db = crate::gc_ledger::tests::TempDb::new("learned-budget-wait");
    let connection = db.connection();
    let id = JobId::try_from("b".repeat(32)).unwrap();
    connection
        .execute(
            "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at)
             VALUES(?1,'BUILD','HOST_LOCAL','SCHEDULED','QUEUED',100)",
            [id.as_str()],
        )
        .unwrap();
    let policy = Policy::default();
    let reservation = Resources {
        cpu_millis: policy.build.reservation.cpu_millis,
        memory_bytes: policy.build.reservation.memory_bytes / 2,
    };
    let mut estimate = evidence(None);
    estimate.p95_memory_bytes = Some(reservation.memory_bytes);
    estimate.reservation_memory_after_bytes = Some(reservation.memory_bytes);
    let effective = effective();
    let learned = compose(
        &policy,
        &signature(TrafficClass::Build),
        &effective,
        Proposal::Learned {
            value: reservation,
            evidence: estimate,
        },
        Proposal::Static,
    );
    let tx = connection.transaction().unwrap();
    for reason in [D::MemoryBudget, D::CpuBudget, D::ClassWindow] {
        learned
            .record_wait(&tx, &id, &effective, reason, 200)
            .unwrap();
    }
    tx.commit().unwrap();
    let rows: Vec<(String, Option<String>)> = connection
        .prepare(
            "SELECT reason_code,learned_evidence_json FROM policy_decisions
             WHERE job_id=?1 AND decision='wait' ORDER BY rowid",
        )
        .unwrap()
        .query_map([id.as_str()], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let codes: Vec<&str> = rows.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(codes, ["memory_budget", "cpu_budget", "class_window"]);
    for (_, recorded) in &rows[..2] {
        let recorded: serde_json::Value =
            serde_json::from_str(recorded.as_deref().expect("learned evidence")).unwrap();
        assert_eq!(recorded["signature"], signature(TrafficClass::Build).key());
        assert_eq!(recorded["p95_memory_bytes"], reservation.memory_bytes);
        assert_eq!(
            recorded["reservation_memory_after_bytes"],
            reservation.memory_bytes
        );
    }
    assert_eq!(rows[2].1, None);
}

/// POL-011 / POL-014: an explored window is admitted as `exploration` with
/// its budget evidence; a window or reservation applied across host
/// profiles names its treatment; a learned estimate keeps its own reason and
/// gains the exploration evidence. The window stays inside `[1, L0]`.
#[test]
fn explored_and_rebased_windows_name_their_reason_and_stay_bounded() {
    let mut policy = Policy::default();
    policy.budget.cpu_millis = 4000;
    let class = TrafficClass::Build;
    let mut explored = evidence(Some(1));
    explored.exploration_budget_before = Some(2);
    explored.exploration_budget_after = Some(1);
    let learned = compose(
        &policy,
        &signature(class),
        &effective(),
        Proposal::Static,
        Proposal::Learned {
            value: 9,
            evidence: explored.clone(),
        },
    );
    assert_eq!(learned.policy.class(class).window, 2, "clamped to L0");
    let (reason, recorded) = Attempt {
        learned: learned.clone(),
        job_id: JobId::try_from("a".repeat(32)).unwrap(),
        effective: effective(),
        now_ms: 1,
    }
    .admit_evidence()
    .map(|(r, e)| (r, e.clone()))
    .unwrap();
    assert_eq!(reason, LearningReason::Exploration);
    assert_eq!(recorded.exploration_budget_after, Some(1));
    assert_eq!(recorded.window_after, Some(2));

    let host = |cores, memory_bytes| arc_policy::learning::HostProfile {
        logical_cores: cores,
        memory_bytes,
    };
    let mut rebased = evidence(Some(2));
    rebased.host_profile = Some(host(4, 8));
    rebased.learned_host_profile = Some(host(8, 16));
    let learned = compose(
        &policy,
        &signature(class),
        &effective(),
        Proposal::Static,
        Proposal::Learned {
            value: 1,
            evidence: rebased,
        },
    );
    assert_eq!(
        learned.admit.as_ref().map(|(r, _)| *r),
        Some(LearningReason::HostProfileRescaled)
    );

    let mut estimate = evidence(None);
    estimate.learned_host_profile = Some(host(8, 16));
    let reservation = policy.class(class).reservation;
    let learned = compose(
        &policy,
        &signature(class),
        &effective(),
        Proposal::Learned {
            value: reservation,
            evidence: estimate,
        },
        Proposal::Learned {
            value: 2,
            evidence: explored,
        },
    );
    let (reason, recorded) = learned.admit.clone().unwrap();
    assert_eq!(reason, LearningReason::HostProfileLowConfidence);
    assert_eq!(recorded.exploration_budget_before, Some(2));
    let mut plain = evidence(None);
    plain.estimate_cpu_millis = Some(1);
    let learned = compose(
        &policy,
        &signature(class),
        &effective(),
        Proposal::Learned {
            value: reservation,
            evidence: plain,
        },
        Proposal::Static,
    );
    assert_eq!(
        learned.admit.map(|(r, _)| r),
        Some(LearningReason::LearnedEstimate)
    );
}
