//! Transaction rollback and retry checks independent of the daemon fixture.
use arc_ipc::{
    jobs::{JobId, Outcome, ProcessIdentity, SpawnReason},
    traffic::{JobRequest, JobResult, LineageContext},
    Classification,
};
use arc_storage::jobs::traffic::{self, OwnerEvidence};

fn database() -> rusqlite::Connection {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
    for migration in arc_storage::MIGRATIONS {
        db.execute_batch(migration.sql).unwrap();
    }
    db
}

fn event_types(db: &rusqlite::Connection, job_id: &JobId) -> Vec<String> {
    db.prepare("SELECT event_type FROM audit_events WHERE entity_id=?1 AND event_type LIKE 'job.%' ORDER BY rowid")
        .unwrap().query_map([job_id.as_str()], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect()
}

#[test]
fn audit_and_job_mutations_roll_back_together_and_retries_do_not_duplicate_events() {
    let mut db = database();
    let observer = ProcessIdentity::capture(std::process::id()).unwrap();
    let job_id = JobId::try_from("a".repeat(32)).unwrap();
    let classification: Classification = serde_json::from_value(serde_json::json!({
        "classification":"BUILD", "locality":"HOST_LOCAL", "reason":"CARGO_BUILD", "uncertainty":"NONE"
    })).unwrap();
    let request = JobRequest::Enqueue {
        job_id: job_id.clone(),
        observer: observer.clone(),
        classification,
        lineage_context: None,
        project: None,
        event: None,
        usage: None,
        scheduling: None,
    };
    let context = LineageContext::try_from("b".repeat(64)).unwrap();
    let evidence = OwnerEvidence::gather(&observer);
    let policy = arc_traffic::Policy::default();
    db.execute_batch("CREATE TRIGGER reject_queued BEFORE INSERT ON audit_events WHEN NEW.event_type='job.queued' BEGIN SELECT RAISE(ABORT, 'injected audit failure'); END;").unwrap();
    assert!(traffic::enqueue(&mut db, &request, &evidence, &policy, &context, None, 10).is_err());
    let count: i64 = db
        .query_row(
            "SELECT count(*) FROM jobs WHERE id=?1",
            [job_id.as_str()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 0, "failed audit insert must roll back job and queue");
    assert_eq!(
        db.query_row("SELECT count(*) FROM traffic_entries", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    db.execute_batch("DROP TRIGGER reject_queued").unwrap();
    db.execute_batch("CREATE TRIGGER reject_admitted BEFORE INSERT ON audit_events WHEN NEW.event_type='job.admitted' BEGIN SELECT RAISE(ABORT, 'injected audit failure'); END;").unwrap();
    assert!(traffic::enqueue(&mut db, &request, &evidence, &policy, &context, None, 10).is_err());
    assert!(event_types(&db, &job_id).is_empty());
    assert_eq!(
        db.query_row("SELECT count(*) FROM jobs", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    db.execute_batch("DROP TRIGGER reject_admitted").unwrap();
    let reply =
        traffic::enqueue(&mut db, &request, &evidence, &policy, &context, None, 10).unwrap();
    let JobResult::Granted {
        permit_generation, ..
    } = reply
    else {
        panic!("expected grant: {reply:?}")
    };
    traffic::enqueue(&mut db, &request, &evidence, &policy, &context, None, 10).unwrap();
    assert_eq!(
        event_types(&db, &job_id),
        ["job.classified", "job.queued", "job.admitted"]
    );
    db.execute_batch("CREATE TRIGGER reject_failed BEFORE INSERT ON audit_events WHEN NEW.event_type='job.failed' BEGIN SELECT RAISE(ABORT, 'injected audit failure'); END;").unwrap();
    let complete = JobRequest::Complete {
        job_id: job_id.clone(),
        observer,
        permit_generation,
        outcome: Outcome::SpawnFailed {
            reason: SpawnReason::NotFound,
            os_code: None,
        },
    };
    assert!(traffic::complete(&mut db, &complete, 11).is_err());
    let (state, finished): (String, Option<i64>) = db
        .query_row(
            "SELECT state,finished_at FROM jobs WHERE id=?1",
            [job_id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, "LAUNCHING");
    assert!(finished.is_none());
    db.execute_batch("DROP TRIGGER reject_failed").unwrap();
    traffic::complete(&mut db, &complete, 11).unwrap();
    traffic::complete(&mut db, &complete, 11).unwrap();
    assert_eq!(
        event_types(&db, &job_id),
        ["job.classified", "job.queued", "job.admitted", "job.failed"]
    );
}

#[test]
fn legacy_lifecycle_records_classification_and_outcome_once() {
    use arc_ipc::jobs::{CompleteRequest, StartRequest};
    use arc_storage::jobs::{self, StartEvidence};
    let mut db = database();
    let observer = ProcessIdentity::capture(std::process::id()).unwrap();
    let job_id = JobId::try_from("d".repeat(32)).unwrap();
    let classification: Classification = serde_json::from_value(serde_json::json!({
        "classification":"BUILD", "locality":"HOST_LOCAL", "reason":"CARGO_BUILD", "uncertainty":"NONE"
    })).unwrap();
    let register = StartRequest::Register {
        job_id: job_id.clone(),
        observer: observer.clone(),
        classification,
        usage: None,
    };
    let evidence = StartEvidence::gather(&register);
    jobs::start(&mut db, &register, &evidence, 10).unwrap();
    jobs::start(&mut db, &register, &evidence, 10).unwrap();
    let claim = StartRequest::Claim {
        job_id: job_id.clone(),
        observer: observer.clone(),
    };
    jobs::start(&mut db, &claim, &StartEvidence::gather(&claim), 11).unwrap();
    let complete = CompleteRequest {
        job_id: job_id.clone(),
        observer,
        outcome: Outcome::SpawnFailed {
            reason: SpawnReason::NotFound,
            os_code: None,
        },
    };
    db.execute_batch("CREATE TRIGGER reject_failed BEFORE INSERT ON audit_events WHEN NEW.event_type='job.failed' BEGIN SELECT RAISE(ABORT, 'injected audit failure'); END;").unwrap();
    assert!(jobs::complete(&mut db, &complete, 12).is_err());
    assert!(jobs::get(&db, &job_id).unwrap().unwrap().outcome.is_none());
    db.execute_batch("DROP TRIGGER reject_failed").unwrap();
    jobs::complete(&mut db, &complete, 12).unwrap();
    jobs::complete(&mut db, &complete, 12).unwrap();
    assert_eq!(event_types(&db, &job_id), ["job.classified", "job.failed"]);
}
