use super::*;
use crate::gc_ledger::tests::TempDb;
use arc_ipc::{
    governor::{GovernorSwitchKey, SetGovernorSwitchRequest},
    jobs::{CompleteRequest, JobId, Outcome},
    meter::job_tree::TreeValue,
};
use arc_policy::{
    evaluator::{evaluate, MissingObservation},
    learning::{LearnedEvidence, LearningGate},
    DecisionKind, NegotiatedReason, ObservationProvider,
};
use rusqlite::params;

fn job(connection: &Connection, number: u32) -> (JobSnapshot, JobMeterReport) {
    let mut report: JobMeterReport = serde_json::from_str(include_str!(
        "../../../../arc-core/tests/fixtures/job-meter-report.json"
    ))
    .unwrap();
    report.job_id = format!("{number:032x}");
    report.report_id = format!("{:032x}", 100 + number);
    report.accounting_relation = arc_core::job_meter::AccountingRelation::CanonicalRoot {
        root_job_id: report.job_id.clone(),
    };
    let id = report.job_id.as_str();
    connection.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,finished_at,exit_code)
         VALUES(?1,'BUILD','HOST_LOCAL','SCHEDULED','SUCCEEDED',100,200,0)",
        [id],
    ).unwrap();
    connection.execute(
        "INSERT INTO job_lifecycle(job_id,registered_at_ms,observer_pid,observer_start_token,
            observer_boot_id,observer_verified_at_ms,child_pid,child_start_token,child_boot_id,
            child_verified_at_ms,classification_reason,classification_uncertainty,launch_claimed_at_ms,
            observation_target,observation_status,observation_at_ms,observation_reason,outcome_kind,
            revision,updated_at_ms,reason) VALUES(?1,100,?2,?3,?4,100,?5,?6,?7,150,
            'CARGO_BUILD','NONE',120,'CHILD','VERIFIED_MATCH',150,'OBSERVED_EXIT','EXITED',3,200,'OBSERVED_EXIT')",
        params![id, report.observer.pid, report.observer.start_token, report.observer.boot_id,
            report.child.pid, report.child.start_token, report.child.boot_id],
    ).unwrap();
    connection
        .execute(
            "INSERT INTO job_meter_summaries(job_id,measurement_aware,terminal_at_ms,
                                        child_bound,relation,root_job_id)
         VALUES(?1,1,200,1,'canonical_root',?1)",
            [id],
        )
        .unwrap();
    let snapshot = crate::jobs::get(connection, &JobId::try_from(id.to_owned()).unwrap())
        .unwrap()
        .unwrap();
    (snapshot, report)
}

fn provisional_tree(job: &JobSnapshot) -> ProcessTreeReport {
    use arc_ipc::meter::job_tree::{Completeness, TreeBasis, SCHEMA_VERSION};
    let sampled = |value| TreeValue {
        value: Some(value),
        basis: TreeBasis::TreeSamples,
    };
    ProcessTreeReport {
        schema_version: SCHEMA_VERSION,
        job_id: job.job_id.as_str().to_owned(),
        terminal: true,
        cpu_core_seconds: sampled(0.5),
        waited_cpu_core_seconds: TreeValue {
            value: None,
            basis: TreeBasis::Unobserved,
        },
        root_sampled_cpu_core_seconds: sampled(0.25),
        unwaited_cpu_core_seconds: sampled(0.25),
        memory_peak_bytes: TreeValue {
            value: Some(32 * 1024 * 1024),
            basis: TreeBasis::TreeSamples,
        },
        disk_read_bytes: TreeValue {
            value: None,
            basis: TreeBasis::Unobserved,
        },
        disk_write_bytes: TreeValue {
            value: None,
            basis: TreeBasis::Unobserved,
        },
        completeness: Completeness::Partial,
        missing_coverage: vec![],
        samples: 1,
        processes: 1,
    }
}

fn store_report(
    connection: &Connection,
    report: &JobMeterReport,
    tree: Option<&ProcessTreeReport>,
) {
    connection
        .execute(
            "UPDATE job_meter_summaries SET report_id=?2,report_json=?3,process_tree_json=?4 WHERE job_id=?1",
            params![
                report.job_id,
                report.report_id,
                serde_json::to_string(report).unwrap(),
                tree.map(|tree| serde_json::to_string(tree).unwrap()),
            ],
        )
        .unwrap();
}

fn learned_audits(connection: &Connection) -> u32 {
    connection
        .query_row(
            "SELECT count(*) FROM audit_events WHERE event_type=?1",
            [learning::AUDIT_EVENT],
            |row| row.get(0),
        )
        .unwrap()
}

fn complete_tree(connection: &Connection, tree: &ProcessTreeReport, now_ms: u64) {
    connection
        .execute(
            "UPDATE job_meter_summaries SET process_tree_json=?2 WHERE job_id=?1",
            params![tree.job_id, serde_json::to_string(tree).unwrap()],
        )
        .unwrap();
    learning::observe::completion(connection, &tree.job_id, tree, now_ms).unwrap();
}

fn set_learning(connection: &Connection, enabled: bool, revision: u64, now_ms: u64) {
    let tx = connection.unchecked_transaction().unwrap();
    crate::governor::set_switch(
        &tx,
        &SetGovernorSwitchRequest {
            key: GovernorSwitchKey::LearningEnabled,
            enabled,
            expected_revision: revision,
            mutation_id: format!("{revision}-{}", "d".repeat(32)),
        },
        now_ms,
    )
    .unwrap();
    tx.commit().unwrap();
    assert_eq!(
        learning::gate(connection).unwrap().learning_enabled,
        enabled
    );
}

#[test]
fn a_tree_only_terminal_job_contributes_once_without_a_native_receipt() {
    let mut db = TempDb::new("learning-tree-only");
    let connection = db.connection();
    let (job, _) = job(connection, 1);
    let tree = provisional_tree(&job);
    let signature = learning::signature(connection, &job).unwrap().unwrap();
    let tuning = learning::tuning();
    let completion = Completion {
        job: &job,
        signature: &signature,
        report: &tree,
        gate: LearningGate::default(),
        tuning: &tuning,
        now_ms: 201,
    };
    on_completion(connection, &completion).unwrap();
    on_completion(
        connection,
        &Completion {
            now_ms: 209,
            ..completion
        },
    )
    .unwrap();

    let read = super::super::read(connection, LearningGate::default(), 210).unwrap();
    assert_eq!(read.prediction_errors.len(), 1);
    let error = &read.prediction_errors[0];
    assert_eq!(error.actual_cpu_core_seconds, tree.cpu_core_seconds.value);
    assert_eq!(error.actual_peak_rss_bytes, tree.memory_peak_bytes.value);
    assert_eq!(error.recorded_at_ms, 201);
    let stats = &read.signatures[0];
    assert_eq!(stats.sample_count, 1);
    assert_eq!(stats.ewma_cpu_core_seconds, Some(0.5));
    assert_eq!(stats.ewma_duration_ms, Some(80));
    assert!(stats.p95_peak_rss_bytes.unwrap() >= tree.memory_peak_bytes.value.unwrap());
    assert_eq!(learned_audits(connection), 1);
}

#[test]
fn tree_completion_folds_immediately_and_late_waited_cpu_refines_it_once() {
    let mut db = TempDb::new("learning-late-report");
    let connection = db.connection();
    let (job, report) = job(connection, 1);
    let signature = learning::signature(connection, &job).unwrap().unwrap();
    let tree = provisional_tree(&job);
    let tuning = learning::tuning();
    let completion = Completion {
        job: &job,
        signature: &signature,
        report: &tree,
        gate: LearningGate::default(),
        tuning: &tuning,
        now_ms: 201,
    };
    on_completion(connection, &completion).unwrap();
    let provisional = super::super::read(connection, LearningGate::default(), 201).unwrap();
    assert_eq!(provisional.prediction_errors.len(), 1);
    assert_eq!(
        provisional.prediction_errors[0].actual_cpu_core_seconds,
        Some(0.5)
    );
    assert_eq!(
        provisional.prediction_errors[0].actual_peak_rss_bytes,
        tree.memory_peak_bytes.value
    );
    assert_eq!(provisional.signatures[0].sample_count, 1);
    assert_eq!(provisional.signatures[0].ewma_cpu_core_seconds, Some(0.5));
    assert_eq!(provisional.signatures[0].ewma_duration_ms, Some(80));
    assert_eq!(learned_audits(connection), 1);

    store_report(connection, &report, Some(&tree));
    on_meter_report(connection, &job, &report, 202).unwrap();
    on_completion(
        connection,
        &Completion {
            now_ms: 203,
            ..completion
        },
    )
    .unwrap();
    on_meter_report(connection, &job, &report, 204).unwrap();
    let read = super::super::read(connection, LearningGate::default(), 205).unwrap();
    assert_eq!(read.prediction_errors.len(), 1);
    let error = &read.prediction_errors[0];
    assert_eq!(error.recorded_at_ms, 201);
    assert_eq!(error.actual_cpu_core_seconds, Some(2.25));
    assert_eq!(error.actual_peak_rss_bytes, tree.memory_peak_bytes.value);
    assert_eq!(read.signatures[0].sample_count, 1);
    assert_eq!(read.signatures[0].ewma_cpu_core_seconds, Some(2.25));
    assert_eq!(read.signatures[0].ewma_duration_ms, Some(3_000));
    assert_eq!(learned_audits(connection), 2);
}

#[test]
fn late_waited_cpu_keeps_the_weight_of_the_original_job_after_interleaving() {
    let mut db = TempDb::new("learning-interleaved-report");
    let connection = db.connection();
    let (first, report) = job(connection, 1);
    let (second, mut second_report) = job(connection, 2);
    let signature = learning::signature(connection, &first).unwrap().unwrap();
    let tree = provisional_tree(&first);
    let tuning = learning::tuning();
    on_completion(
        connection,
        &Completion {
            job: &first,
            signature: &signature,
            report: &tree,
            gate: LearningGate::default(),
            tuning: &tuning,
            now_ms: 201,
        },
    )
    .unwrap();
    second_report.cpu_core_seconds.total = Some(5.0);
    second_report.run_elapsed.seconds = Some(4.0);
    store_report(connection, &second_report, None);
    on_meter_report(connection, &second, &second_report, 202).unwrap();
    store_report(connection, &report, Some(&tree));
    on_meter_report(connection, &first, &report, 203).unwrap();

    let read = super::super::read(connection, LearningGate::default(), 204).unwrap();
    assert_eq!(read.prediction_errors.len(), 2);
    assert_eq!(read.signatures[0].sample_count, 1);
    let expected = tuning.ewma_alpha * 5.0 + (1.0 - tuning.ewma_alpha) * 2.25;
    let actual = read.signatures[0].ewma_cpu_core_seconds.unwrap();
    assert!((expected - actual).abs() < 1e-12, "{actual} vs {expected}");
    let expected_duration = tuning.ewma_alpha * 4_000.0 + (1.0 - tuning.ewma_alpha) * 3_000.0;
    assert_eq!(
        read.signatures[0].ewma_duration_ms,
        Some(expected_duration.round() as u64)
    );
    assert_eq!(learned_audits(connection), 3);
}

#[test]
fn native_report_received_while_learning_is_off_is_excluded_after_reenable() {
    let mut db = TempDb::new("learning-terminal-gate");
    let connection = db.connection();
    let (job, report) = job(connection, 1);
    let tree = provisional_tree(&job);
    set_learning(connection, false, 0, 201);
    crate::job_meter::report(connection, &report, 202).unwrap();
    set_learning(connection, true, 1, 203);
    complete_tree(connection, &tree, 204);
    crate::job_meter::report(connection, &report, 205).unwrap();

    let read = super::super::read(connection, LearningGate::default(), 206).unwrap();
    assert!(read.prediction_errors.is_empty());
    assert!(read.signatures.is_empty());
    assert_eq!(learned_audits(connection), 0);
}

fn assert_tree_first_gate(complete: impl FnOnce(&Connection, &JobSnapshot, &ProcessTreeReport)) {
    let mut db = TempDb::new("learning-terminal-tree-first");
    let connection = db.connection();
    let (job, report) = job(connection, 1);
    let tree = provisional_tree(&job);
    set_learning(connection, false, 0, 201);
    complete(connection, &job, &tree);
    set_learning(connection, true, 1, 203);
    crate::job_meter::report(connection, &report, 204).unwrap();

    let read = super::super::read(connection, LearningGate::default(), 205).unwrap();
    assert!(read.prediction_errors.is_empty());
    assert!(read.signatures.is_empty());
    assert_eq!(learned_audits(connection), 0);
}

#[test]
fn tree_completion_while_learning_is_off_excludes_a_late_native_report() {
    assert_tree_first_gate(|connection, _, tree| complete_tree(connection, tree, 202));
}

#[test]
fn late_duration_keeps_an_earlier_native_duration_after_meter_expiry() {
    let mut db = TempDb::new("learning-expired-duration");
    let connection = db.connection();
    let (first, first_report) = job(connection, 1);
    let (second, mut second_report) = job(connection, 2);
    let expiry = arc_core::job_meter::JOB_METADATA_RETENTION_MS + 200;
    connection
        .execute(
            "UPDATE job_lifecycle SET outcome_kind=NULL,observation_status='MISSING',
             observation_reason='PROCESS_MISSING',reason='PROCESS_MISSING',
             observation_at_ms=?2,updated_at_ms=?2 WHERE job_id=?1",
            params![second.job_id.as_str(), expiry as i64],
        )
        .unwrap();
    connection
        .execute(
            "UPDATE jobs SET state='OUTCOME_UNKNOWN',exit_code=NULL,finished_at=NULL WHERE id=?1",
            [second.job_id.as_str()],
        )
        .unwrap();
    connection
        .execute(
            "UPDATE job_meter_summaries SET terminal_at_ms=?2 WHERE job_id=?1",
            params![second.job_id.as_str(), expiry as i64],
        )
        .unwrap();
    crate::job_meter::report(connection, &first_report, 201).unwrap();
    let tree = provisional_tree(&second);
    complete_tree(connection, &tree, expiry);
    let before = super::super::read(connection, LearningGate::default(), expiry).unwrap();
    assert_eq!(before.prediction_errors.len(), 2);
    assert_eq!(before.signatures[0].ewma_duration_ms, Some(3_000));

    assert_eq!(crate::job_meter::expire(connection, expiry).unwrap(), 1);
    let expired = crate::job_meter::summary(connection, first.job_id.as_str(), expiry).unwrap();
    assert!(matches!(
        expired.accounting,
        arc_core::job_meter::SummaryAccounting::Expired {}
    ));

    crate::jobs::complete(
        connection,
        &CompleteRequest {
            job_id: second.job_id,
            observer: second.observer,
            outcome: Outcome::Exited { code: 0 },
        },
        expiry + 1,
    )
    .unwrap();
    second_report.run_elapsed.seconds = Some(4.0);
    second_report.terminated_at_ms = Some(expiry + 1);
    crate::job_meter::report(connection, &second_report, expiry + 2).unwrap();

    let alpha = learning::tuning().ewma_alpha;
    let expected = (alpha * 4_000.0 + (1.0 - alpha) * 3_000.0).round() as u64;
    let read = super::super::read(connection, LearningGate::default(), expiry + 2).unwrap();
    assert_eq!(read.signatures[0].ewma_duration_ms, Some(expected));
}

#[test]
fn native_only_report_updates_cpu_and_retains_the_admission_prediction() {
    let mut db = TempDb::new("learning-native-only");
    let connection = db.connection();
    let (held, report) = job(connection, 1);
    let (other, mut other_report) = job(connection, 2);
    let signature = learning::signature(connection, &held).unwrap().unwrap();
    let tuning = learning::tuning();
    let mut initial = CostStats::empty(&tuning);
    initial.fold(
        Observation {
            cpu_core_seconds: Some(0.125),
            peak_rss_bytes: Some(4096),
            duration_ms: Some(500),
        },
        &tuning,
    );
    repo::save(
        connection,
        &signature,
        &repo::StatsRow {
            key: signature.key(),
            stats: initial,
            fallback_reason: None,
            fallback_at_ms: None,
        },
        &tuning,
        101,
    )
    .unwrap();

    connection.execute(
        "INSERT INTO permits(id,job_id,state,memory_bytes_est,reserved_at,cpu_millis_est,generation)
         VALUES(?1,?1,'RELEASED',8192,110,250,1)",
        [held.job_id.as_str()],
    ).unwrap();
    let evidence = LearnedEvidence::new(&signature.key());
    let tx = connection.unchecked_transaction().unwrap();
    MissingObservation.with_observation(&mut |input| {
        crate::policy::learned::record(
            &tx,
            &held.job_id,
            &evaluate(input),
            DecisionKind::Admit,
            NegotiatedReason::Learning(LearningReason::LearnedEstimate),
            Some(&evidence),
            Some(1),
            110,
        )
        .unwrap();
    });
    let attribution = Some((LearningReason::LearnedEstimate, &evidence));
    admitted::record_cpu_prediction(&tx, &held.job_id, 1, attribution).unwrap();
    tx.commit().unwrap();

    other_report.cpu_core_seconds.user = Some(4.25);
    other_report.cpu_core_seconds.total = Some(5.0);
    on_meter_report(connection, &other, &other_report, 201).unwrap();
    let changed = repo::load(connection, &signature.key()).unwrap().unwrap();
    assert_eq!(changed.stats.sample_count, 1);
    assert!(changed.stats.ewma_cpu_core_seconds.unwrap() > 0.125);

    // Re-observing the grant after another completion must retain its prediction.
    admitted::record_cpu_prediction(connection, &held.job_id, 1, attribution).unwrap();
    on_meter_report(connection, &held, &report, 202).unwrap();
    let read = super::super::read(connection, LearningGate::default(), 203).unwrap();
    assert_eq!(read.signatures[0].sample_count, 1);
    assert_eq!(read.signatures[0].ewma_duration_ms, Some(1775));
    assert_eq!(read.prediction_errors.len(), 2);
    let learned = &read.prediction_errors[0];
    assert_eq!(learned.job_id, held.job_id.as_str());
    assert_eq!(learned.predicted_cpu_core_seconds, Some(0.125));
    assert_eq!(learned.actual_cpu_core_seconds, Some(2.0));
    assert_eq!(learned.cpu_error_percent, Some(1500.0));
    assert_eq!(learned.predicted_peak_rss_bytes, Some(8192));
    assert_eq!(learned.actual_peak_rss_bytes, None);
    assert_eq!(learned.rss_error_bytes, None);
    assert_eq!(read.prediction_errors[1].predicted_cpu_core_seconds, None);
}
