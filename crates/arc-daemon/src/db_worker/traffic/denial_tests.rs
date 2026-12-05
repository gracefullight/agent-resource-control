//! Authorization must remain decisive while the audit writer is blocked.
use super::*;
use crate::{
    db_worker::{start_with_test_hooks, DbConfig, WorkerTestHooks},
    limits::RuntimeLimits,
    runtime_metrics::{Gauge, RuntimeMetrics},
};
use std::{
    num::NonZeroUsize,
    sync::{mpsc, Arc},
    time::Duration,
};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stalled_audit_writer_does_not_delay_traffic_authorization_denial() {
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    connection.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
    for migration in arc_storage::MIGRATIONS {
        connection.execute_batch(migration.sql).unwrap();
    }
    let limits = RuntimeLimits::default();
    let metrics = Arc::new(RuntimeMetrics::new(&limits));
    let (started, observed) = mpsc::sync_channel(1);
    let (release, waiting) = mpsc::sync_channel(1);
    let mut worker = start_with_test_hooks(
        connection,
        DbConfig {
            queue_capacity: NonZeroUsize::new(8).unwrap(),
            busy_timeout: Duration::from_secs(1),
            execution_timeout: Duration::from_secs(1),
        },
        Arc::clone(&metrics),
        WorkerTestHooks {
            started,
            release: waiting,
        },
    )
    .unwrap();
    let observer = ProcessIdentity::capture(std::process::id()).unwrap();
    let request = JobRequest::Enqueue {
        job_id: JobId::try_from("e".repeat(32)).unwrap(),
        observer: observer.clone(),
        classification: serde_json::from_value(serde_json::json!({
            "classification":"BUILD", "locality":"HOST_LOCAL",
            "reason":"CARGO_BUILD", "uncertainty":"NONE"
        }))
        .unwrap(),
        lineage_context: None,
        project: None,
        event: None,
        usage: None,
        scheduling: None,
    };
    let client = worker.client();
    let denial = tokio::spawn(handle(
        client,
        request,
        observer.pid + 1,
        Instant::now() + Duration::from_millis(1500),
    ));
    observed.recv_timeout(Duration::from_secs(60)).unwrap();
    let result = tokio::time::timeout(Duration::from_millis(400), denial)
        .await
        .expect("denial exceeded the CLI exchange budget")
        .unwrap();
    assert_eq!(result, Err(arc_ipc::ERROR_INVALID_REQUEST));
    assert_eq!(metrics.snapshot().gauge(Gauge::DbExecuting).high_water, 1);
    drop(release);
    worker
        .shutdown(tokio::time::Instant::now() + Duration::from_secs(2))
        .await
        .unwrap();
}
