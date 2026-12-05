use super::{read, repo};
use crate::gc_ledger::tests::TempDb;
use arc_policy::learning::{
    cost_model::{CostStats, Observation},
    FallbackReason, LearningGate, PolicyTuning, ToolFamily, WorkloadSignature,
    LEARNING_POLICY_VERSION,
};
use arc_traffic::TrafficClass;

const MIB: u64 = 1024 * 1024;

fn signature() -> WorkloadSignature {
    WorkloadSignature {
        class: TrafficClass::Build,
        tool_family: ToolFamily::Cargo,
        project_key: Some("a".repeat(64)),
        os_arch: "macos-aarch64".into(),
    }
}

fn tuning() -> PolicyTuning {
    PolicyTuning {
        min_samples: 2,
        confidence_threshold: 0.6,
        ..PolicyTuning::default()
    }
}

fn trained(samples: u64) -> repo::StatsRow {
    let tuning = tuning();
    let mut stats = CostStats::empty(&tuning);
    for _ in 0..samples {
        stats.fold(
            Observation {
                cpu_core_seconds: Some(0.1),
                peak_rss_bytes: Some(24 * MIB),
                duration_ms: Some(1000),
            },
            &tuning,
        );
    }
    repo::StatsRow {
        key: signature().key(),
        stats,
        fallback_reason: None,
        fallback_at_ms: None,
    }
}

/// POL-002: a signature's statistics persist and reload exactly, keyed on
/// the signature (never a path or vendor); the read reports the P95, the
/// rounded EWMA and the confidence, and a fallback is visible.
#[test]
fn statistics_round_trip_and_the_read_reports_them() {
    let mut db = TempDb::new("learning-stats");
    let connection = db.connection();
    let tuning = tuning();
    let mut row = trained(2);
    repo::save(connection, &signature(), &row, &tuning, 10).unwrap();
    assert_eq!(repo::load(connection, &row.key).unwrap(), Some(row.clone()));
    assert_eq!(repo::active_fallback(connection).unwrap(), None);

    let read = read::read(connection, LearningGate::default(), 11).unwrap();
    let stats = &read.signatures[0];
    assert_eq!(stats.signature, signature().key());
    assert_eq!(
        (stats.class.as_str(), stats.tool_family.as_str()),
        ("BUILD", "CARGO")
    );
    assert_eq!(stats.sample_count, 2);
    assert_eq!(stats.p95_peak_rss_bytes, row.stats.p95_bytes(&tuning));
    assert_eq!(stats.ewma_peak_rss_bytes, Some(24 * MIB));
    assert_eq!(stats.confidence_permille, 666);
    assert_eq!(stats.policy_version, LEARNING_POLICY_VERSION);
    assert!(read.prediction_errors.is_empty());

    row.fallback_reason = Some(FallbackReason::UnderPredictionCritical);
    row.fallback_at_ms = Some(12);
    repo::save(connection, &signature(), &row, &tuning, 12).unwrap();
    assert_eq!(
        repo::active_fallback(connection).unwrap(),
        Some((row.key.clone(), FallbackReason::UnderPredictionCritical))
    );
    let read = read::read(connection, LearningGate::default(), 13).unwrap();
    assert_eq!(
        read.signatures[0].fallback_reason,
        Some(FallbackReason::UnderPredictionCritical)
    );
}

/// MET-028: actual minus predicted in bytes and percent; an unknown value
/// is `null`, never 0; one row per job.
#[test]
fn prediction_errors_are_actual_minus_predicted_and_unknowns_stay_null() {
    let mut db = TempDb::new("learning-errors");
    let connection = db.connection();
    let job = "b".repeat(32);
    let row = repo::ErrorRow {
        job_id: job.clone(),
        signature_key: signature().key(),
        learned: true,
        predicted_peak_rss_bytes: Some(100 * MIB),
        actual_peak_rss_bytes: Some(150 * MIB),
        predicted_cpu_core_seconds: None,
        actual_cpu_core_seconds: Some(0.5),
    };
    assert_eq!(row.rss_error_bytes(), Some((50 * MIB) as i64));
    assert_eq!(row.rss_error_percent(), Some(50.0));
    assert_eq!(row.cpu_error_percent(), None);
    assert!(!repo::has_error(connection, &job).unwrap());
    repo::insert_error(connection, &row, 20).unwrap();
    let twice = repo::ErrorRow {
        actual_peak_rss_bytes: Some(1),
        ..row.clone()
    };
    repo::insert_error(connection, &twice, 21).unwrap();
    assert!(repo::has_error(connection, &job).unwrap());
    assert_eq!(
        repo::errors_with_peak_since(connection, &row.signature_key, 20).unwrap(),
        1
    );
    assert_eq!(
        repo::errors_with_peak_since(connection, &row.signature_key, 21).unwrap(),
        0
    );
    let read = read::read(connection, LearningGate::default(), 22).unwrap();
    let error = &read.prediction_errors[0];
    assert_eq!(read.prediction_errors.len(), 1);
    assert_eq!(error.basis, "learned");
    assert_eq!(error.actual_peak_rss_bytes, Some(150 * MIB));
    assert_eq!(error.rss_error_bytes, Some((50 * MIB) as i64));
    assert_eq!(error.rss_error_percent, Some(50.0));
    assert_eq!(error.predicted_cpu_core_seconds, None);
    assert_eq!(error.cpu_error_percent, None);
}

#[test]
fn evidence_carries_the_learned_values_and_nulls_without_statistics() {
    let tuning = tuning();
    let key = signature().key();
    let empty = repo::evidence(&key, None, &tuning);
    assert_eq!(
        (
            empty.sample_count,
            empty.p95_memory_bytes,
            empty.estimate_memory_bytes
        ),
        (0, None, None)
    );
    let row = trained(3);
    let evidence = repo::evidence(&key, Some(&row), &tuning);
    assert!(evidence.is_valid());
    assert_eq!(evidence.sample_count, 3);
    assert_eq!(evidence.confidence_permille, 750);
    assert_eq!(evidence.p95_memory_bytes, row.stats.p95_bytes(&tuning));
    assert_eq!(evidence.estimate_memory_bytes, Some(24 * MIB));
    let cpu = evidence.estimate_cpu_millis.unwrap();
    assert!((100..=101).contains(&cpu), "{cpu}");
}
