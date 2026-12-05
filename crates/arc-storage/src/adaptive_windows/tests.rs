use super::*;
use crate::gc_ledger::tests::TempDb;
use arc_core::meter::MemoryPressure;
use arc_ipc::{
    jobs::{JobId, JobSnapshot},
    meter::job_tree::{Completeness, ProcessTreeReport, TreeBasis, TreeValue},
};
use arc_policy::learning::{FallbackReason, ToolFamily};

const MIB: u64 = 1024 * 1024;

fn signature() -> WorkloadSignature {
    WorkloadSignature {
        class: TrafficClass::Build,
        tool_family: ToolFamily::Gradle,
        project_key: None,
        os_arch: "macos-aarch64".into(),
    }
}

fn job(connection: &Connection, n: u8, state: &str, started: i64, finished: Option<i64>) -> String {
    let id = format!("{n:032x}");
    connection
        .execute(
            "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,started_at,finished_at,exit_code)
             VALUES(?1,'BUILD','HOST_LOCAL','OBSERVE',?2,?3,?3,?4,CASE WHEN ?2='SUCCEEDED' THEN 0 END)",
            rusqlite::params![id, state, started, finished],
        )
        .unwrap();
    id
}

/// The observation row folds samples (first swap, max swap, highest
/// pressure, max overlap); recent runs, counts and the solo baseline read
/// only terminal jobs; a change bumps the version and keeps the previous
/// window; the read clamps to the daemon's L0 bound.
#[test]
fn observations_fold_and_window_rows_change_by_version() {
    let mut db = TempDb::new("adaptive-windows");
    let c = db.connection();
    let key = signature().key();
    let mut wide = Policy::default();
    wide.budget.cpu_millis = 4000;
    let row = store::ensure(c, &signature(), 1, 2, 10).unwrap();
    assert_eq!((row.size, row.l0_bound, row.version), (1, 2, 1));
    // A smaller bound later clamps the window; the same bound writes nothing.
    assert_eq!(
        store::ensure(c, &signature(), 1, 2, 11)
            .unwrap()
            .updated_at_ms,
        10
    );

    let solo = job(c, 1, "SUCCEEDED", 100, Some(200));
    let a = job(c, 2, "FAILED", 300, Some(600));
    let running = job(c, 3, "RUNNING", 300, None);
    let normal = Some(MemoryPressure::Normal);
    store::observe(c, &solo, &key, Some(5 * MIB), normal, 1, 150).unwrap();
    store::observe(c, &a, &key, Some(MIB), normal, 1, 350).unwrap();
    store::observe(
        c,
        &a,
        &key,
        Some(9 * MIB),
        Some(MemoryPressure::Critical),
        2,
        400,
    )
    .unwrap();
    store::observe(c, &a, &key, None, normal, 1, 450).unwrap();
    store::observe(c, &running, &key, Some(MIB), normal, 2, 450).unwrap();
    assert_eq!(store::consume_completion(c, &running, &key).unwrap(), None);
    assert_eq!(
        store::consume_completion(c, &"f".repeat(32), &key).unwrap(),
        None
    );
    assert_eq!(store::sample_count(c, &key).unwrap(), 2);
    let runs = store::recent_runs(c, &key, None, 10).unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].overlap, 2);
    assert_eq!(runs[0].max_pressure, Some(MemoryPressure::Critical));
    assert_eq!(runs[0].swap_growth_bytes, Some(8 * MIB as i64));
    assert!(!runs[0].succeeded && runs[1].succeeded);
    assert_eq!(runs[0].duration_ms, Some(300));
    assert_eq!(store::recent_runs(c, &key, Some(100), 10).unwrap().len(), 1);
    assert_eq!(store::solo_baseline(c, &key).unwrap(), Some(100));
    assert_eq!(store::active(c, "BUILD").unwrap(), 0);
    assert_eq!(store::estimates(c, &key).unwrap(), (None, None));

    store::note(
        c,
        &key,
        Some(0.5),
        Some(7),
        Some((adaptive::Direction::Grow, 1)),
        500,
    )
    .unwrap();
    let mut before = store::load(c, &key).unwrap().unwrap();
    assert_eq!(before.recent_failure_rate, Some(0.5));
    before.recent_failure_rate = Some(0.0);
    store::change(c, &before, 2, LearningReason::WindowGrown, None, 600).unwrap();
    // A stale version never writes twice.
    assert!(store::change(c, &before, 2, LearningReason::WindowGrown, None, 601).is_err());
    let grown = stored(c, &signature()).unwrap().unwrap();
    assert_eq!(
        (
            grown.size,
            grown.version,
            grown.previous_window,
            grown.previous_failure_rate
        ),
        (2, 2, Some(1), Some(0.0))
    );
    assert_eq!(grown.last_reason, Some(LearningReason::WindowGrown));
    store::change(
        c,
        &grown,
        1,
        LearningReason::FallbackL0,
        Some(FallbackReason::SwapGrowthRegression),
        700,
    )
    .unwrap();

    let gate = LearningGate::default();
    let read = read(c, gate, &wide, 0).unwrap();
    assert_eq!(read.windows.len(), 1);
    let w = &read.windows[0];
    assert_eq!(
        (w.window, w.l0_bound, w.static_window, w.version),
        (1, 2, 1, 3)
    );
    assert_eq!(
        w.fallback_reason,
        Some(FallbackReason::SwapGrowthRegression)
    );
    assert_eq!(w.last_change_at_ms, Some(700));
    assert!(arc_ipc::learning::decode_adaptive_windows(&serde_json::json!(read)).is_ok());
    // The default budget bounds Build at 1: the read never reports above it.
    store::change(
        c,
        &store::load(c, &key).unwrap().unwrap(),
        2,
        LearningReason::WindowGrown,
        None,
        800,
    )
    .unwrap();
    assert_eq!(
        super::read(c, gate, &Policy::default(), 0).unwrap().windows[0].window,
        1
    );
    store::prune(c, &key).unwrap();
    assert_eq!(store::sample_count(c, &key).unwrap(), 2);
    assert_eq!(store::pressure_tag(MemoryPressure::Warning), "warning");
    assert_eq!(class_of("TEST"), Some(TrafficClass::Test));
    assert_eq!(class_of("DEV_SERVER"), None);
}

fn clean_completion(c: &Connection, n: u8, started: i64, finished: i64) -> JobSnapshot {
    let id = job(c, n, "SUCCEEDED", started, Some(finished));
    c.execute(
        "INSERT INTO job_lifecycle(job_id,registered_at_ms,observer_pid,observer_start_token,
           observer_boot_id,observer_verified_at_ms,child_pid,child_start_token,child_boot_id,
           child_verified_at_ms,classification_reason,classification_uncertainty,launch_claimed_at_ms,
           observation_target,observation_status,observation_at_ms,observation_reason,outcome_kind,
           revision,updated_at_ms,reason)
         VALUES(?1,?2,100,'1001',?4,?2,101,'1002',?4,?2,'GRADLE_BUILD','NONE',?2,
           'CHILD','VERIFIED_MATCH',?2,'OBSERVED_EXIT','EXITED',3,?3,'OBSERVED_EXIT')",
        rusqlite::params![id, started, finished, "00000000-0000-0000-0000-000000000001"],
    )
    .unwrap();
    crate::jobs::get(c, &JobId::try_from(id).unwrap())
        .unwrap()
        .unwrap()
}

#[test]
fn a_second_meter_finalization_cannot_advance_the_window_after_the_interval() {
    let mut db = TempDb::new("adaptive-completion-replay");
    let c = db.connection();
    let signature = signature();
    let key = signature.key();
    let initial = store::ensure(c, &signature, 1, 3, 1).unwrap();
    store::change(c, &initial, 2, LearningReason::WindowGrown, None, 10).unwrap();
    let tuning = PolicyTuning {
        min_samples: 1,
        hysteresis_count: 1,
        regression_window_jobs: 1,
        adaptive_interval_ms: 100,
        ..PolicyTuning::default()
    };
    let normal = Some(MemoryPressure::Normal);
    let complete = |job: &JobSnapshot, now_ms, waited: Option<f64>| {
        let cpu = TreeValue {
            value: Some(1.0),
            basis: TreeBasis::TreeSamples,
        };
        let bytes = TreeValue {
            value: None,
            basis: TreeBasis::Unobserved,
        };
        let report = ProcessTreeReport {
            schema_version: arc_ipc::meter::job_tree::SCHEMA_VERSION,
            job_id: job.job_id.as_str().to_owned(),
            terminal: true,
            cpu_core_seconds: cpu.clone(),
            waited_cpu_core_seconds: TreeValue {
                value: waited,
                basis: if waited.is_some() {
                    TreeBasis::WaitedRusage
                } else {
                    TreeBasis::Unobserved
                },
            },
            root_sampled_cpu_core_seconds: cpu.clone(),
            unwaited_cpu_core_seconds: cpu,
            memory_peak_bytes: bytes.clone(),
            disk_read_bytes: bytes.clone(),
            disk_write_bytes: bytes,
            completeness: Completeness::Partial,
            missing_coverage: Vec::new(),
            samples: 1,
            processes: 1,
        };
        on_completion(
            c,
            &Completion {
                job,
                signature: &signature,
                report: &report,
                gate: LearningGate::default(),
                tuning: &tuning,
                now_ms,
            },
        )
        .unwrap();
    };
    let audit_count = || {
        c.query_row(
            "SELECT count(*) FROM audit_events WHERE event_type='policy.changed' AND entity_id=?1",
            [crate::learning::AUDIT_ENTITY],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };

    let first = clean_completion(c, 1, 20, 30);
    store::observe(c, first.job_id.as_str(), &key, Some(0), normal, 1, 30).unwrap();
    complete(&first, 31, None);
    let pending = stored(c, &signature).unwrap().unwrap();
    assert_eq!(
        (pending.size, pending.version, pending.updated_at_ms),
        (2, 2, 31)
    );
    assert_eq!(audit_count(), 0);

    // Meter's waited usage arrives once the interval allows another step.
    complete(&first, 110, Some(1.0));
    assert_eq!(stored(c, &signature).unwrap().unwrap(), pending);
    assert_eq!(audit_count(), 0);

    let overlapping = clean_completion(c, 2, 5, 100);
    store::observe(c, overlapping.job_id.as_str(), &key, Some(0), normal, 1, 99).unwrap();
    let fresh = clean_completion(c, 3, 40, 109);
    store::observe(c, fresh.job_id.as_str(), &key, Some(0), normal, 1, 108).unwrap();
    // A completion from the previous window cannot use another job's outcome.
    complete(&overlapping, 111, None);
    assert_eq!(stored(c, &signature).unwrap().unwrap(), pending);
    assert_eq!(audit_count(), 0);

    complete(&fresh, 112, None);
    let grown = stored(c, &signature).unwrap().unwrap();
    assert_eq!(
        (grown.size, grown.version, grown.last_change_at_ms),
        (3, 3, Some(112))
    );
    assert_eq!(audit_count(), 1);
}

#[test]
fn a_shrunk_window_above_static_uses_its_previous_version_as_the_regression_baseline() {
    let mut db = TempDb::new("adaptive-shrunk-regression");
    let c = db.connection();
    let signature = signature();
    let key = signature.key();
    let initial = store::ensure(c, &signature, 1, 3, 1).unwrap();
    store::change(c, &initial, 2, LearningReason::WindowGrown, None, 10).unwrap();
    let grown = store::load(c, &key).unwrap().unwrap();
    store::change(c, &grown, 3, LearningReason::WindowGrown, None, 20).unwrap();
    store::note(
        c,
        &key,
        Some(0.25),
        Some(128 * MIB as i64),
        Some((adaptive::Direction::Shrink, 3)),
        30,
    )
    .unwrap();
    let grown = store::load(c, &key).unwrap().unwrap();
    store::change(c, &grown, 2, LearningReason::WindowShrunk, None, 30).unwrap();
    let shrunk = store::load(c, &key).unwrap().unwrap();
    assert_eq!(shrunk.previous_window, Some(3));
    assert_eq!(shrunk.previous_failure_rate, Some(0.25));
    assert_eq!(shrunk.previous_swap_growth_bytes, Some(128 * MIB as i64));

    let tuning = PolicyTuning {
        regression_window_jobs: 1,
        ..PolicyTuning::default()
    };
    let normal = Some(MemoryPressure::Normal);
    for (n, growth, expected) in [
        (1, 600 * MIB, Step::Keep),
        (
            2,
            650 * MIB,
            Step::Fallback(FallbackReason::SwapGrowthRegression),
        ),
    ] {
        let started = 30 + i64::from(n) * 10;
        let id = job(c, n, "SUCCEEDED", started, Some(started + 3));
        store::observe(c, &id, &key, Some(0), normal, 1, (started + 1) as u64).unwrap();
        store::observe(c, &id, &key, Some(growth), normal, 1, (started + 2) as u64).unwrap();
        let runs = store::recent_runs(c, &key, shrunk.last_change_at_ms, 1).unwrap();
        let assessment = adaptive::assess(&shrunk.window(1), &runs, None, 10, &tuning, 60);
        assert_eq!(assessment.step, expected);
    }
}
