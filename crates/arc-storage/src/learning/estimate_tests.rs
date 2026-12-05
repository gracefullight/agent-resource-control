use super::*;
use rusqlite::params;
use serde_json::{json, Value};

const T: u64 = 1_800_000_000_000;
const GIB: u64 = 1 << 30;
const CARGO: &str = "BUILD|CARGO|-|macos-aarch64";
const GRADLE: &str = "BUILD|GRADLE|-|macos-aarch64";

fn migrated() -> Connection {
    let mut db = Connection::open_in_memory().unwrap();
    crate::migration::migrate(&mut db, crate::migration::MIGRATIONS).unwrap();
    db
}

fn stats(db: &Connection, signature: &str, samples: u64, confidence: f64) {
    db.execute(
        "INSERT INTO policy_learning_stats(signature_key,job_class,tool_family,os_arch,
           sample_count,rss_histogram_json,confidence,policy_version,updated_at_ms)
         VALUES(?1,'BUILD','CARGO','macos-aarch64',?2,'[]',?3,'arc-l1-learning-v1',?4)",
        params![signature, samples as i64, confidence, T as i64],
    )
    .unwrap();
}

/// One recorded decision with learned evidence.
fn decision(db: &Connection, kind: &str, at: u64, evidence: Value) {
    db.execute(
        "INSERT INTO policy_decisions(id,policy_version,decision,reason_code,created_at,
           recorded_at_ms,learned_evidence_json)
         VALUES(lower(hex(randomblob(16))),'policy-v1',?1,'learned_estimate',?2,?2,?3)",
        params![kind, at as i64, evidence.to_string()],
    )
    .unwrap();
}

fn evidence(signature: &str, memory: (u64, u64), cpu: Option<(u64, u64)>) -> Value {
    json!({
        "policy_version": "arc-l1-learning-v1", "signature": signature,
        "sample_count": 6, "confidence_permille": 900,
        "estimate_memory_bytes": null, "p95_memory_bytes": memory.1,
        "estimate_cpu_millis": null,
        "reservation_memory_before_bytes": memory.0,
        "reservation_memory_after_bytes": memory.1,
        "reservation_cpu_before_millis": cpu.map(|c| c.0),
        "reservation_cpu_after_millis": cpu.map(|c| c.1),
        "window_before": null, "window_after": null,
        "fallback_reason": null, "pressure": "normal"
    })
}

/// MTR-016 item 1: the estimate compares the mean static L0 reservation
/// with the learned one over the recorded admission decisions, labelled
/// Estimated, with its basis: learned samples of the decisions' signatures,
/// their sample-weighted confidence, the policy version and the inputs.
#[test]
fn mtr_016_estimate_compares_static_l0_with_learned_reservations_and_serves_its_basis() {
    let db = migrated();
    stats(&db, CARGO, 4, 0.5);
    stats(&db, GRADLE, 6, 0.9);
    // Learned, but no decision used it: not part of the basis.
    stats(&db, "TEST|PYTEST|-|macos-aarch64", 50, 0.1);
    decision(
        &db,
        "admit",
        T,
        evidence(CARGO, (4 * GIB, 2 * GIB), Some((2000, 1000))),
    );
    decision(
        &db,
        "admit",
        T + 5,
        evidence(GRADLE, (4 * GIB, 3 * GIB), Some((2000, 1500))),
    );
    // Not eligible: a wait, a fallback, no learned reservation.
    decision(&db, "wait", T + 6, evidence(CARGO, (9 * GIB, GIB), None));
    let mut fallback = evidence(CARGO, (9 * GIB, 9 * GIB), None);
    fallback["fallback_reason"] = json!("failure_rate_regression");
    decision(&db, "admit", T + 7, fallback);
    let mut unlearned = evidence(CARGO, (9 * GIB, 9 * GIB), None);
    unlearned["reservation_memory_after_bytes"] = Value::Null;
    decision(&db, "admit", T + 8, unlearned);

    let estimate = read(&db, T).unwrap();
    assert_eq!(estimate.label, EstimateLabel::Estimated);
    assert_eq!(estimate.unavailable_reason, None);
    assert_eq!(estimate.sample_count, 10);
    // (4 × 0.5 + 6 × 0.9) / 10 = 0.74.
    assert_eq!(estimate.confidence_permille, 740);
    assert_eq!(
        estimate.policy_version.as_deref(),
        Some("arc-l1-learning-v1")
    );
    assert_eq!(
        estimate.inputs,
        EstimateInputs {
            learned_signatures: 2,
            recorded_decisions: 2,
            static_policy: arc_policy::L0_PROFILE.to_owned(),
            window_start_ms: Some(T),
            window_end_ms: Some(T + 5),
        }
    );
    assert_eq!(
        estimate.values,
        vec![
            EstimatedValue {
                quantity: EstimateQuantity::ReservedMemoryBytes,
                static_l0: Some((4 * GIB) as f64),
                learned: Some((5 * GIB / 2) as f64),
            },
            EstimatedValue {
                quantity: EstimateQuantity::ReservedCpuMillis,
                static_l0: Some(2000.0),
                learned: Some(1250.0),
            },
        ]
    );
    // Never a measured SavingsReport: its own wire type.
    let wire = serde_json::to_value(&estimate).unwrap();
    assert_eq!(wire["label"], "Estimated");
    assert!(serde_json::from_value::<arc_ipc::meter::savings::SavingsReport>(wire).is_err());
}

/// Without a recorded decision, or without a learned sample for the
/// decisions' signatures, the estimate is unavailable with a reason and has
/// no values: never 0.
#[test]
fn mtr_016_estimate_without_its_basis_is_unavailable_with_a_reason() {
    let db = migrated();
    let none = read(&db, T).unwrap();
    assert_eq!(
        none.unavailable_reason.as_deref(),
        Some(NO_RECORDED_DECISIONS)
    );
    assert!(none.values.is_empty());
    assert_eq!((none.sample_count, none.confidence_permille), (0, 0));
    assert_eq!(none.policy_version, None);
    decision(&db, "admit", T, evidence(CARGO, (4 * GIB, 2 * GIB), None));
    stats(&db, CARGO, 0, 0.0);
    let unlearned = read(&db, T).unwrap();
    assert_eq!(
        unlearned.unavailable_reason.as_deref(),
        Some(NO_LEARNED_SAMPLES)
    );
    assert!(unlearned.values.is_empty());
    assert_eq!(unlearned.inputs.recorded_decisions, 1);
    assert_eq!(unlearned.label, EstimateLabel::Estimated);
}
