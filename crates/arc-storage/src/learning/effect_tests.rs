use super::*;
use arc_ipc::governor::{GovernorSwitchKey, SetGovernorSwitchRequest};
use arc_ipc::meter::learning_effect::{decode_result, LearningEffect, SCHEMA_VERSION};

const T: u64 = 1_800_000_000_000;
const MINUTE: u64 = 60_000;

fn migrated() -> Connection {
    let mut db = Connection::open_in_memory().unwrap();
    crate::migration::migrate(&mut db, crate::migration::MIGRATIONS).unwrap();
    db
}

/// `learning.enabled` through the production switch, at `at`.
fn learning(db: &mut Connection, enabled: bool, revision: u64, at: u64) {
    let request = SetGovernorSwitchRequest {
        key: GovernorSwitchKey::LearningEnabled,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "c".repeat(32)),
    };
    let tx = db.transaction().unwrap();
    crate::governor::set_switch(&tx, &request, at).unwrap();
    tx.commit().unwrap();
}

fn id(n: u32) -> String {
    format!("{n:032x}")
}

/// A finished job, its canonical-root CPU total and its admitted root
/// Traffic entry that waited `wait` ms.
fn job(db: &Connection, n: u32, at: u64, cpu: f64, wait: u64) {
    db.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,finished_at)
         VALUES(?1,'BUILD','HOST_LOCAL','SCHEDULED','SUCCEEDED',?2,?2)",
        params![id(n), at as i64],
    )
    .unwrap();
    db.execute(
        "INSERT INTO job_meter_summaries(job_id,measurement_aware,relation,root_job_id,
           terminal_at_ms,report_id,report_json) VALUES(?1,1,'canonical_root',?1,?2,?1,?3)",
        params![
            id(n),
            at as i64,
            format!(r#"{{"cpu_core_seconds":{{"total":{cpu}}}}}"#)
        ],
    )
    .unwrap();
    db.execute(
        "INSERT INTO traffic_entries(job_id,state,queued_at_ms,granted_at_ms,generation,context)
         VALUES(?1,'COMPLETED',?2,?3,1,?4)",
        params![id(n), (at - wait) as i64, at as i64, format!("{n:064x}")],
    )
    .unwrap();
}

fn prediction(db: &Connection, n: u32, at: u64, percent: f64) {
    db.execute(
        "INSERT INTO policy_prediction_errors(job_id,signature_key,basis,rss_error_percent,
           policy_version,recorded_at_ms) VALUES(?1,'BUILD|CARGO|-|macos-aarch64','learned',?2,
           'arc-l1-learning-v1',?3)",
        params![id(n), percent, at as i64],
    )
    .unwrap();
}

fn pressure(db: &Connection, resource: &str, level: &str, at: u64) {
    db.execute(
        "INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at)
         VALUES(lower(hex(randomblob(16))),'WARN','resource.pressure',?1,?2,?3)",
        params![
            resource,
            format!(r#"{{"resource":"{resource}","level":"{level}","source":"meter"}}"#),
            at as i64
        ],
    )
    .unwrap();
}

fn observation(db: &Connection, n: u32, at: u64, first: u64, max: u64, consumed: bool) {
    let stamp = at as i64 | if consumed { 1 << 52 } else { 0 };
    db.execute(
        "INSERT INTO policy_job_observations(job_id,signature_key,samples,first_swap_used_bytes,
           max_swap_used_bytes,max_pressure,max_overlap,updated_at_ms)
         VALUES(?1,'BUILD|CARGO|-|macos-aarch64',2,?2,?3,'normal',1,?4)",
        params![id(n), first as i64, max as i64, stamp],
    )
    .unwrap();
}

fn version(
    db: &Connection,
    id: u32,
    parent: Option<u32>,
    at: u64,
    active: bool,
    from: Option<u32>,
) {
    db.execute(
        "INSERT INTO policy_versions(id,policy_version,parent_id,learned_state_json,active,
           rolled_back_from,created_at_ms) VALUES(?1,'arc-l1-learning-v1',?2,'{}',?3,?4,?5)",
        params![id, parent, active, from, at as i64],
    )
    .unwrap();
}

fn cell(value: Option<f64>, sample_count: u64) -> EffectCell {
    EffectCell {
        value,
        sample_count,
    }
}

fn row(effect: &BeforeAfter, metric: EffectMetric) -> (EffectCell, EffectCell) {
    let row = effect.metrics.iter().find(|r| r.metric == metric).unwrap();
    (row.before, row.after)
}

/// The reply passes the frozen wire validator (five metrics in order).
fn wire(effect: &BeforeAfter) {
    let reply = LearningEffect {
        schema_version: SCHEMA_VERSION,
        before_after: effect.clone(),
        savings_estimate: super::super::estimate::read(&migrated(), T).unwrap(),
    };
    assert!(decode_result(&serde_json::to_value(reply).unwrap()).is_ok());
}

/// POL-013 item 1: without a recorded activation or learned version there
/// is no split, and every cell is "no data", never 0.
#[test]
fn pol_013_without_a_recorded_split_every_cell_is_no_data() {
    let db = migrated();
    job(&db, 1, T, 3600.0, 1000);
    let effect = read(&db, T).unwrap();
    assert_eq!(effect.split, None);
    assert_eq!(effect.active_policy_version_id, None);
    assert_eq!(effect.metrics.len(), 5);
    for row in &effect.metrics {
        assert_eq!((row.before, row.after), (NO_DATA, NO_DATA));
    }
    wire(&effect);
}

/// POL-013 item 1: split at the recorded learning activation; the five
/// metrics before and after are computed from recorded rows with their
/// sample counts, and a metric without rows is "no data".
#[test]
fn pol_013_splits_at_the_recorded_activation_and_reports_the_five_metrics() {
    let mut db = migrated();
    let on = T;
    learning(&mut db, false, 0, on - 60 * MINUTE);
    learning(&mut db, true, 1, on);
    let before = on - 30 * MINUTE;
    // Before: errors 10 and -30 (mean |e| 20); 2 jobs, 2 core-hours;
    // waits 1000 and 3000; 2 memory pressure events (disk is not counted);
    // no swap observation.
    prediction(&db, 1, before, 10.0);
    prediction(&db, 2, before + 1, -30.0);
    job(&db, 1, before, 3600.0, 1000);
    job(&db, 2, before + 1, 3600.0, 3000);
    pressure(&db, "memory", "warning", before);
    pressure(&db, "memory", "critical", before + 1);
    pressure(&db, "disk", "critical", before + 2);
    // After (from the activation itself): errors 5, -5, 2 (mean 4); one
    // job of 0.5 core-hours (2 per core-hour); wait 500; no pressure
    // event; 2 swap observations of which one grew, one masked by the
    // consumption bit.
    prediction(&db, 3, on, 5.0);
    prediction(&db, 4, on + 1, -5.0);
    prediction(&db, 5, on + 2, 2.0);
    job(&db, 3, on, 1800.0, 500);
    observation(&db, 3, on, 100, 900, false);
    observation(&db, 4, on + 1, 100, 100, true);
    let effect = read(&db, on).unwrap();
    assert_eq!(
        effect.split,
        Some(SplitPoint {
            kind: SplitKind::Activation,
            at_ms: on,
            policy_version_id: None
        })
    );
    use EffectMetric as M;
    let expect = [
        (
            M::PredictionErrorPercent,
            cell(Some(20.0), 2),
            cell(Some(4.0), 3),
        ),
        (M::JobsPerCoreHour, cell(Some(1.0), 2), cell(Some(2.0), 1)),
        (M::PressureEvents, cell(Some(2.0), 2), NO_DATA),
        (M::SwapEvents, NO_DATA, cell(Some(1.0), 2)),
        (M::QueueWaitMs, cell(Some(2000.0), 2), cell(Some(500.0), 1)),
    ];
    for (metric, before, after) in expect {
        assert_eq!(row(&effect, metric), (before, after), "{metric:?}");
    }
    wire(&effect);
}

/// A later OFF closes the "after" period; a newer activation wins over a
/// learned version, and without one the first learned version splits.
/// The active version and the version a rollback left are reported.
#[test]
fn pol_013_activation_period_ends_at_deactivation_and_versions_split_otherwise() {
    let mut db = migrated();
    version(&db, 1, None, T - 90 * MINUTE, false, None);
    version(&db, 2, Some(1), T - 80 * MINUTE, false, None);
    // A rollback re-activated version 1 and names the version it left.
    db.execute(
        "UPDATE policy_versions SET active=1,rolled_back_from=2 WHERE id=1",
        [],
    )
    .unwrap();
    job(&db, 1, T - 85 * MINUTE, 3600.0, 10);
    job(&db, 2, T - 50 * MINUTE, 1800.0, 20);
    job(&db, 3, T - 5 * MINUTE, 900.0, 30);
    let versioned = read(&db, T).unwrap();
    assert_eq!(
        versioned.split,
        Some(SplitPoint {
            kind: SplitKind::PolicyVersion,
            at_ms: T - 90 * MINUTE,
            policy_version_id: Some(1)
        })
    );
    assert_eq!(
        (
            versioned.active_policy_version_id,
            versioned.rolled_back_from_id
        ),
        (Some(1), Some(2))
    );
    assert_eq!(
        row(&versioned, EffectMetric::QueueWaitMs),
        (NO_DATA, cell(Some(20.0), 3))
    );
    wire(&versioned);
    learning(&mut db, false, 0, T - 70 * MINUTE);
    learning(&mut db, true, 1, T - 60 * MINUTE);
    learning(&mut db, false, 2, T - 10 * MINUTE);
    let activated = read(&db, T).unwrap();
    assert_eq!(
        activated.split.as_ref().map(|s| s.kind),
        Some(SplitKind::Activation)
    );
    assert_eq!(
        activated.split.as_ref().map(|s| s.at_ms),
        Some(T - 60 * MINUTE)
    );
    // After = [activation, deactivation): only job 2 (0.5 core-hours).
    assert_eq!(
        row(&activated, EffectMetric::JobsPerCoreHour),
        (cell(Some(1.0), 1), cell(Some(2.0), 1))
    );
    assert_eq!(
        row(&activated, EffectMetric::QueueWaitMs),
        (cell(Some(10.0), 1), cell(Some(20.0), 1))
    );
    wire(&activated);
}
