//! Phase 4 learning-and-foreground Lane C (task-2c) against a real resident
//! daemon, through the registered Tauri commands only (MockRuntime IPC,
//! production `DesktopBridge`).
//!
//! - Seam: `meter_jobs_per_core_hour` and `meter_learning_effect` are
//!   registered and carry the daemon's typed replies verbatim, within the
//!   frozen contract (the query window, the five before/after metrics in
//!   order, and the `Estimated` label).
//! - MTR-017 item 1, POL-013 item 1 and MTR-016 item 1 on seeded recorded
//!   rows: the exact jobs per core-hour, the before/after metrics split at
//!   the first learned policy version with the active and rolled-back-from
//!   versions, and the Estimated savings with its basis.
//!
//! Only recorded rows are seeded through fixture storage; every reply is
//! the daemon's.
use super::sweep_daemon::{call, SweepDaemon};
use super::*;
use arc_ipc::meter::{
    core_hours::{CoreHoursQuery, JobsPerCoreHour},
    learning_effect::{
        EffectCell, EffectMetric, EstimateLabel, EstimateQuantity, LearningEffect, SplitKind,
    },
    trend::TrendRange,
};
use rusqlite::{params, Connection};

const HOUR_MS: u64 = 3_600_000;

#[test]
fn phase4_learning_effect_commands_are_registered_and_typed() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());

    let query = CoreHoursQuery {
        range: TrendRange::Day,
        end_ms: 1_780_000_000_000,
    };
    let read: JobsPerCoreHour = call(&app, "meter_jobs_per_core_hour", json!({ "query": query }));
    assert_eq!(read.query, query);
    assert_eq!(query.window(), Some((read.start_ms, read.end_ms)));
    // An invalid window never reaches the daemon.
    assert!(app
        .invoke(
            "meter_jobs_per_core_hour",
            json!({ "query": {"range": "day", "end_ms": u64::MAX} })
        )
        .is_err());

    let effect: LearningEffect = call(&app, "meter_learning_effect", json!({}));
    let metrics: Vec<EffectMetric> = effect
        .before_after
        .metrics
        .iter()
        .map(|row| row.metric)
        .collect();
    assert_eq!(metrics, EffectMetric::ALL);
    assert_eq!(effect.savings_estimate.label, EstimateLabel::Estimated);
    assert!(app.invoke("meter_learning_effects", json!({})).is_err());
}

fn job(db: &Connection, n: u32, finished_at: u64, cpu: f64, wait_ms: u64) {
    let id = format!("{n:032x}");
    db.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,finished_at)
         VALUES(?1,'BUILD','HOST_LOCAL','SCHEDULED','SUCCEEDED',?2,?2)",
        params![id, finished_at as i64],
    )
    .unwrap();
    db.execute(
        "INSERT INTO job_meter_summaries(job_id,measurement_aware,relation,root_job_id,
           terminal_at_ms,report_id,report_json) VALUES(?1,1,'canonical_root',?1,?2,?1,?3)",
        params![
            id,
            finished_at as i64,
            format!(r#"{{"cpu_core_seconds":{{"total":{cpu}}}}}"#)
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO traffic_entries(job_id,state,queued_at_ms,granted_at_ms,generation,context)
         VALUES(?1,'COMPLETED',?2,?3,1,?4)",
        params![
            id,
            (finished_at - wait_ms) as i64,
            finished_at as i64,
            format!("{n:064x}")
        ],
    )
    .unwrap();
}

fn cell(value: Option<f64>, sample_count: u64) -> EffectCell {
    EffectCell {
        value,
        sample_count,
    }
}

/// MTR-017 item 1, POL-013 item 1 and MTR-016 item 1 through the registered
/// commands: jobs per core-hour is exact (3 jobs over 1.5 core-hours is 2),
/// the before/after metrics split at the first learned policy version and
/// name the active version a rollback restored and the version it left,
/// and the estimate is labelled Estimated with its full basis.
#[test]
fn phase4_learning_effect_commands_serve_core_hours_before_after_and_the_estimate() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let db = Connection::open(&daemon.fixture.database).unwrap();
    db.busy_timeout(Duration::from_secs(10)).unwrap();
    let split = now - 3 * HOUR_MS;
    // Before the first version: one job of 1 core-hour that waited 4 s.
    job(&db, 1, split - HOUR_MS, 3600.0, 4000);
    // After: 3 jobs of 1.5 core-hours in all, waits 100, 200 and 300 ms.
    job(&db, 2, now - 2 * HOUR_MS, 1800.0, 100);
    job(&db, 3, now - 2 * HOUR_MS, 1800.0, 200);
    job(&db, 4, now - 2 * HOUR_MS, 1800.0, 300);
    // Version 1, then 2; a rollback re-activated 1 and names 2.
    for (id, parent, at) in [(1, None, split), (2, Some(1), split + HOUR_MS)] {
        db.execute(
            "INSERT INTO policy_versions(id,policy_version,parent_id,learned_state_json,active,
               created_at_ms) VALUES(?1,'arc-l1-learning-v1',?2,'{}',0,?3)",
            params![id, parent, at as i64],
        )
        .unwrap();
    }
    db.execute(
        "UPDATE policy_versions SET active=1,rolled_back_from=2 WHERE id=1",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO policy_prediction_errors(job_id,signature_key,basis,rss_error_percent,
           policy_version,recorded_at_ms) VALUES(?1,'BUILD|CARGO|-|macos-aarch64','learned',
           -12.5,'arc-l1-learning-v1',?2)",
        params![format!("{:032x}", 2), (now - 2 * HOUR_MS) as i64],
    )
    .unwrap();
    db.execute(
        "INSERT INTO policy_learning_stats(signature_key,job_class,tool_family,os_arch,
           sample_count,rss_histogram_json,confidence,policy_version,updated_at_ms)
         VALUES('BUILD|CARGO|-|macos-aarch64','BUILD','CARGO','macos-aarch64',5,'[]',0.6,
           'arc-l1-learning-v1',?1)",
        params![now as i64],
    )
    .unwrap();
    let evidence = json!({
        "policy_version": "arc-l1-learning-v1", "signature": "BUILD|CARGO|-|macos-aarch64",
        "sample_count": 5, "confidence_permille": 600,
        "estimate_memory_bytes": 1u64 << 30, "p95_memory_bytes": 1u64 << 30,
        "estimate_cpu_millis": null,
        "reservation_memory_before_bytes": 4u64 << 30,
        "reservation_memory_after_bytes": 1u64 << 30,
        "reservation_cpu_before_millis": null, "reservation_cpu_after_millis": null,
        "window_before": null, "window_after": null,
        "fallback_reason": null, "pressure": "normal"
    });
    db.execute(
        "INSERT INTO policy_decisions(id,job_id,policy_version,decision,reason_code,created_at,
           recorded_at_ms,learned_evidence_json) VALUES('seeded-learned-admit',?1,'policy-v1',
           'admit','learned_estimate',?2,?2,?3)",
        params![
            format!("{:032x}", 2),
            (now - 2 * HOUR_MS) as i64,
            evidence.to_string()
        ],
    )
    .unwrap();
    drop(db);

    let query = CoreHoursQuery {
        range: TrendRange::Day,
        end_ms: now,
    };
    let read: JobsPerCoreHour = call(&app, "meter_jobs_per_core_hour", json!({ "query": query }));
    assert_eq!(
        (read.completed_jobs, read.measured_jobs),
        (4, 4),
        "{read:?}"
    );
    assert_eq!(read.cpu_core_hours, Some(2.5));
    assert_eq!(read.jobs_per_core_hour, Some(1.6));

    let effect: LearningEffect = call(&app, "meter_learning_effect", json!({}));
    let ba = &effect.before_after;
    let point = ba.split.as_ref().expect("split at the first version");
    assert_eq!(
        (point.kind, point.at_ms, point.policy_version_id),
        (SplitKind::PolicyVersion, split, Some(1))
    );
    assert_eq!(
        (ba.active_policy_version_id, ba.rolled_back_from_id),
        (Some(1), Some(2))
    );
    let row = |metric: EffectMetric| {
        let row = ba.metrics.iter().find(|r| r.metric == metric).unwrap();
        (row.before, row.after)
    };
    assert_eq!(
        row(EffectMetric::JobsPerCoreHour),
        (cell(Some(1.0), 1), cell(Some(2.0), 3))
    );
    assert_eq!(
        row(EffectMetric::QueueWaitMs),
        (cell(Some(4000.0), 1), cell(Some(200.0), 3))
    );
    assert_eq!(
        row(EffectMetric::PredictionErrorPercent),
        (cell(None, 0), cell(Some(12.5), 1))
    );
    assert_eq!(
        row(EffectMetric::SwapEvents),
        (cell(None, 0), cell(None, 0))
    );

    let estimate = &effect.savings_estimate;
    assert_eq!(estimate.label, EstimateLabel::Estimated);
    assert_eq!(estimate.unavailable_reason, None);
    assert_eq!(
        (estimate.sample_count, estimate.confidence_permille),
        (5, 600)
    );
    assert_eq!(
        estimate.policy_version.as_deref(),
        Some("arc-l1-learning-v1")
    );
    assert_eq!(
        (
            estimate.inputs.learned_signatures,
            estimate.inputs.recorded_decisions
        ),
        (1, 1)
    );
    let memory = estimate
        .values
        .iter()
        .find(|v| v.quantity == EstimateQuantity::ReservedMemoryBytes)
        .unwrap();
    assert_eq!(
        (memory.static_l0, memory.learned),
        (Some((4u64 << 30) as f64), Some((1u64 << 30) as f64))
    );
    let cpu = estimate
        .values
        .iter()
        .find(|v| v.quantity == EstimateQuantity::ReservedCpuMillis)
        .unwrap();
    assert_eq!((cpu.static_l0, cpu.learned), (None, None));
}
