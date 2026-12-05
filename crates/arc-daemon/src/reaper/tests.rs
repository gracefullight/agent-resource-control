//! Reaper pass unit tests below the real-daemon journey.
use super::*;
use crate::{
    db_worker::{DbConfig, DbWorker},
    limits::RuntimeLimits,
    runtime_metrics::RuntimeMetrics,
};
use arc_core::process_identity::ProcessIdentity;
use arc_ipc::{
    jobs::{CompleteRequest, Outcome, StartRequest},
    reaper::ChildEvidence,
};
use arc_storage::{
    jobs::{self, StartEvidence},
    reaper::{self, Registration},
};
use std::{fs, num::NonZeroUsize, path::PathBuf};

struct Database(PathBuf);

impl Drop for Database {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// This isolates the retry mechanism below the real-daemon journey. It
/// seeds the prerequisite state through storage, not the expected event.
#[tokio::test]
async fn failed_completion_write_keeps_accepted_capability_until_retry_commits() {
    let root = std::env::temp_dir().join(format!(
        "arc-reaper-audit-retry-{}",
        arc_core::process_identity::random_job_id().unwrap()
    ));
    fs::create_dir(&root).unwrap();
    let database = Database(root);
    let path = database.0.join("db");
    let mut connection = arc_storage::open_and_migrate(&path).unwrap();
    let id = JobId::try_from("00000000000000000000000000000001".to_owned()).unwrap();
    let observer = ProcessIdentity::capture(std::process::id()).unwrap();
    let child = ProcessIdentity::capture(unsafe { libc::getppid() } as u32).unwrap();
    let classification = serde_json::from_value(serde_json::json!({
        "classification": "UNKNOWN", "locality": "UNKNOWN",
        "reason": "UNSUPPORTED_SYNTAX", "uncertainty": "OBSERVE"
    }))
    .unwrap();
    for request in [
        StartRequest::Register {
            job_id: id.clone(),
            observer: observer.clone(),
            classification,
            usage: None,
        },
        StartRequest::Claim {
            job_id: id.clone(),
            observer: observer.clone(),
        },
        StartRequest::Attach {
            job_id: id.clone(),
            observer: observer.clone(),
            child: child.clone(),
        },
    ] {
        jobs::start(
            &mut connection,
            &request,
            &StartEvidence::gather(&request),
            100,
        )
        .unwrap();
    }
    let child = ChildEvidence {
        process: child,
        parent_pid: observer.pid,
        executable: "/fixture".into(),
        executable_device: 1,
        executable_inode: 2,
        real_uid: unsafe { libc::getuid() },
        effective_uid: unsafe { libc::geteuid() },
    };
    let registration = Registration {
        job_id: id.clone(),
        observer: observer.clone(),
        child: child.clone(),
        session: observer.clone(),
    };
    reaper::register(&mut connection, &registration, 200).unwrap();
    reaper::end_session(&mut connection, &id, 300).unwrap();
    reaper::decide(
        &mut connection,
        &Decision {
            job_id: id.clone(),
            state: DecisionState::Terminating,
            reason: "SIGTERM_REQUESTED",
            observed_at_ms: 400,
            evidence: serde_json::json!({}),
            tracking: Tracking::Keep,
        },
    )
    .unwrap();
    jobs::complete(
        &mut connection,
        &CompleteRequest {
            job_id: id.clone(),
            observer: observer.clone(),
            outcome: Outcome::Signaled {
                signal: libc::SIGTERM as u8,
                core_dumped: false,
            },
        },
        500,
    )
    .unwrap();
    let candidate = reaper::inventory(&connection, 600, 1).unwrap().remove(0);
    connection.execute_batch("CREATE TRIGGER reject_gc_completion BEFORE INSERT ON audit_events WHEN NEW.event_type='gc.delete.completed' BEGIN SELECT RAISE(ABORT,'test audit failure'); END;").unwrap();
    let registry = Registry::default();
    assert!(registry.insert_fixture(
        &id,
        Capability {
            observer: observer.clone(),
            child,
            session: observer,
            endpoint: "/fixture".into(),
            token: "fixture".into(),
            term_sent_at_ms: Some(400),
            kill_sent_at_ms: None,
            accepted: true,
        }
    ));
    let config = DbConfig {
        queue_capacity: NonZeroUsize::new(2).unwrap(),
        busy_timeout: Duration::from_millis(30),
        execution_timeout: Duration::from_secs(1),
    };
    let mut worker = DbWorker::start(
        connection,
        config,
        Arc::new(RuntimeMetrics::new(&RuntimeLimits::default())),
    )
    .unwrap();
    let client = worker.client();
    let pass = Pass {
        client: &client,
        registry: &registry,
        policy: &Policy::PROCESS,
        now_ms: 600,
        sweep: None,
    };
    pass.consider(&candidate).await;
    assert!(
        registry.get(&id).is_some(),
        "accepted capability lost on rollback"
    );
    let read = rusqlite::Connection::open(&path).unwrap();
    let state = || {
        read.query_row(
            "SELECT state FROM resource_objects WHERE resource_identity=?1",
            [id.as_str()],
            |row| row.get::<_, String>(0),
        )
        .unwrap()
    };
    assert_eq!(state(), "TERMINATING");
    let count = |class: &str| {
        read.query_row(
            "SELECT count(*) FROM audit_events WHERE event_type=?1",
            [class],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(count("gc.delete.completed"), 0);
    read.execute_batch("DROP TRIGGER reject_gc_completion")
        .unwrap();
    pass.consider(&candidate).await;
    assert_eq!(state(), "RECLAIMED");
    assert_eq!(count("gc.delete.completed"), 1);
    assert_eq!(count("gc.delete.failed"), 0);
    assert!(registry.get(&id).is_none());
    drop(read);
    worker
        .shutdown(tokio::time::Instant::now() + Duration::from_secs(60))
        .await
        .unwrap();
}

#[test]
fn the_bounded_reaper_is_off_unless_explicitly_selected() {
    assert_eq!(parse(None), Ok(None));
    assert_eq!(
        parse(Some(std::ffi::OsStr::new("process"))),
        Ok(Some(Policy::PROCESS))
    );
    for value in ["", "on", "1", "true", "PROCESS", "process ", "sweeper"] {
        assert_eq!(parse(Some(std::ffi::OsStr::new(value))), Err(INVALID));
    }
    assert_eq!(Policy::PROCESS.session_grace_ms, 600_000);
    assert_eq!(
        (Policy::PROCESS.term_grace_ms, Policy::PROCESS.allow_kill),
        (5_000, true)
    );
}
