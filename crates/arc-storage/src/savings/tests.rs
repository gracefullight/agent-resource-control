use super::*;
use arc_ipc::meter::{savings::MODEL_BASIS, TerminalOutcome};

fn db() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    for migration in crate::MIGRATIONS {
        db.execute_batch(migration.sql).unwrap();
    }
    db
}
fn observation(id: usize, mode: ObservationMode, elapsed_ns: u64) -> ComparisonObservation {
    ComparisonObservation {
        id: format!("{id:032x}"),
        mode,
        workload_digest: "a".repeat(64),
        workload_revision: Some("e".repeat(64)),
        scope_digest: "b".repeat(64),
        started_at_ms: 10,
        finished_at_ms: 11,
        elapsed_ns,
        outcome: TerminalOutcome::Exited { code: 0 },
        basis: MODEL_BASIS.into(),
        managed_job_id: (mode == ObservationMode::On).then(|| "c".repeat(32)),
    }
}
fn insert_raw(db: &Connection, o: &ComparisonObservation) {
    db.execute("INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at) VALUES(?1,'INFO',?2,?1,?3,12)", params![o.id, EVENT, serde_json::to_string(o).unwrap()]).unwrap();
}

#[test]
fn observations_are_validated_immutable_bounded_and_not_forged_as_managed() {
    let mut db = db();
    let off = observation(1, ObservationMode::Off, 40);
    record(&mut db, &off, 12).unwrap();
    record(&mut db, &off, 20).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM audit_events", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    let mut changed = off.clone();
    changed.elapsed_ns = 41;
    assert_eq!(record(&mut db, &changed, 20), Err(JobError::Conflict));
    changed.id = "NOT-an-id".into();
    assert_eq!(record(&mut db, &changed, 20), Err(JobError::InvalidRequest));
    changed = off.clone();
    changed.elapsed_ns = 0;
    assert_eq!(record(&mut db, &changed, 20), Err(JobError::InvalidRequest));
    changed = off.clone();
    changed.finished_at_ms = 21;
    assert_eq!(record(&mut db, &changed, 20), Err(JobError::InvalidRequest));
    let fake = observation(2, ObservationMode::On, 100);
    assert_eq!(record(&mut db, &fake, 20), Err(JobError::InvalidRequest));
}

#[test]
fn comparisons_reject_mismatches_and_expired_baselines_and_reclaim_is_recorded_only() {
    let mut db = db();
    let off = observation(1, ObservationMode::Off, 40);
    record(&mut db, &off, 12).unwrap();
    let on = observation(2, ObservationMode::On, 60);
    insert_raw(&db, &on);
    let query = ComparisonRequest {
        baseline_id: off.id.clone(),
        observation_id: on.id.clone(),
    };
    let first = report(&mut db, Some(&query), 100).unwrap();
    match first.estimate {
        PerformanceEstimate::Available {
            saved_ns,
            saved_percent,
            ..
        } => {
            assert_eq!(saved_ns, -20);
            assert_eq!(saved_percent, -50.0);
        }
        _ => panic!("missing matched estimate"),
    }
    assert_eq!(
        first.reclaimed_availability,
        ReclaimAvailability::Unavailable
    );
    assert_eq!(first.reclaimed_bytes, None);
    let mut mismatch = on.clone();
    mismatch.id = format!("{:032x}", 3);
    mismatch.scope_digest = "d".repeat(64);
    insert_raw(&db, &mismatch);
    let mismatched = ComparisonRequest {
        baseline_id: off.id.clone(),
        observation_id: mismatch.id,
    };
    assert!(
        matches!(report(&mut db, Some(&mismatched), 100).unwrap().estimate, PerformanceEstimate::Unavailable { reason } if reason == "scope_mismatch")
    );
    db.execute("INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,state) VALUES('r','CACHE','fixture','PROVEN','RECLAIMED')", []).unwrap();
    db.execute("INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,ended_at,reclaimed_allocated_bytes) VALUES('g','r','TEST','fixture','PARTIAL_FAILURE',50,4096)", []).unwrap();
    db.execute("INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,ended_at,reclaimed_allocated_bytes) VALUES('outside','r','TEST','fixture','RECLAIMED',100,999)", []).unwrap();
    let reclaim = report(&mut db, Some(&query), 100).unwrap();
    assert_eq!(reclaim.reclaimed_bytes, Some(4096));
    assert_eq!(reclaim.reclaimed_availability, ReclaimAvailability::Partial);
    assert_eq!(
        (
            reclaim.reclaimed_measured_operations,
            reclaim.reclaimed_eligible_operations
        ),
        (1, 1)
    );
    assert!(savings::decode_report(&serde_json::to_value(reclaim).unwrap()).is_ok());
    db.execute("INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,ended_at,reclaimed_allocated_bytes) VALUES('invalid','r','TEST','fixture','RECLAIMED',60,'not-a-byte-count')", []).unwrap();
    let incomplete = report(&mut db, Some(&query), 100).unwrap();
    assert_eq!(incomplete.reclaimed_bytes, Some(4096));
    assert_eq!(
        (
            incomplete.reclaimed_measured_operations,
            incomplete.reclaimed_eligible_operations
        ),
        (1, 2)
    );
    assert_eq!(
        incomplete.reclaimed_availability,
        ReclaimAvailability::Partial
    );
    for id in 10..138 {
        insert_raw(&db, &observation(id, ObservationMode::Off, 20));
    }
    assert!(
        matches!(report(&mut db, Some(&query), 100).unwrap().estimate, PerformanceEstimate::Unavailable { reason } if reason == "missing_baseline")
    );
}
