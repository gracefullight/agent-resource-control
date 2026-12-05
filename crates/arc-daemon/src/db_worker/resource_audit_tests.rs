//! The resource pressure audit under a saturated client queue (Lane A repair).
use super::*;
use crate::{
    db_worker::{jobs, start_with_test_hooks, DbConfig, DbError, DbWorker, WorkerTestHooks},
    limits::RuntimeLimits,
    runtime_metrics::{Counter, RuntimeMetrics},
};
use std::{
    num::NonZeroUsize,
    path::PathBuf,
    sync::{mpsc as sync_mpsc, Arc},
};

const WATCHDOG: Duration = Duration::from_secs(60);

/// A migrated database in its own directory, removed on drop.
struct Database(PathBuf);
impl Database {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "arc-resource-audit-{}-{}",
            std::process::id(),
            arc_core::process_identity::random_job_id().unwrap()
        ));
        std::fs::create_dir(&root).unwrap();
        Self(root.join("arc.sqlite3"))
    }
    fn rows(&self) -> Vec<(String, String, serde_json::Value)> {
        let connection = rusqlite::Connection::open(&self.0).unwrap();
        let rows = connection
            .prepare("SELECT id,entity_id,payload_redacted_json FROM audit_events WHERE event_type='resource.pressure' ORDER BY rowid")
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    serde_json::from_str(&row.get::<_, String>(2)?).unwrap(),
                ))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect();
        rows
    }
}
impl Drop for Database {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

type Started = (
    DbWorker,
    Arc<RuntimeMetrics>,
    sync_mpsc::Receiver<()>,
    sync_mpsc::SyncSender<()>,
);

fn start(database: &Database) -> Started {
    let config = DbConfig {
        queue_capacity: NonZeroUsize::new(2).unwrap(),
        busy_timeout: Duration::from_millis(30),
        execution_timeout: Duration::from_secs(30),
    };
    // The gauges are bounded by the queue size; the worker's own timeouts
    // come from `config`.
    let limits = RuntimeLimits {
        db_queue: config.queue_capacity,
        ..RuntimeLimits::default()
    };
    limits.validate().unwrap();
    let metrics = Arc::new(RuntimeMetrics::new(&limits));
    let (started, observed) = sync_mpsc::sync_channel(1);
    let (release, wait) = sync_mpsc::sync_channel(1);
    let connection = arc_storage::open_and_migrate(&database.0).unwrap();
    let hooks = WorkerTestHooks {
        started,
        release: wait,
    };
    let worker = start_with_test_hooks(connection, config, Arc::clone(&metrics), hooks).unwrap();
    (worker, metrics, observed, release)
}

fn rejected(metrics: &RuntimeMetrics) -> u64 {
    metrics.snapshot().counter(Counter::DbRejected)
}

fn deadline() -> Instant {
    Instant::now() + WATCHDOG
}

/// Retry until nothing is pending, waking at the recorder's own schedule.
async fn drain(recorder: &mut Recorder, client: &DbClient) {
    tokio::time::timeout(WATCHDOG, async {
        while recorder.pending() > 0 {
            if let Some(at) = recorder.next_attempt(Instant::now()) {
                tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await;
            }
            assert!(recorder.flush(client).await, "worker stopped");
        }
    })
    .await
    .expect("pressure audit watchdog: rows still pending after 60 s");
}

/// With every client queue slot taken and the one maintenance position held
/// by retention-class work, the pressure row is refused without counting as
/// a client rejection, is kept after the level returns to Normal, and
/// commits once the writer frees the position, while the queued client
/// requests also complete.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pressure_row_and_client_requests_progress_past_a_saturated_client_queue() {
    let database = Database::new();
    let (mut worker, metrics, started, release) = start(&database);
    let client = worker.client();
    // The writer holds one client request; two more fill the client queue.
    let active = client.try_doctor(deadline()).unwrap();
    started.recv_timeout(WATCHDOG).unwrap();
    let queued = [
        client.try_doctor(deadline()).unwrap(),
        client.try_doctor(deadline()).unwrap(),
    ];
    assert!(matches!(client.try_doctor(deadline()), Err(DbError::Busy)));
    let client_rejections = rejected(&metrics);
    assert_eq!(client_rejections, 1);
    // Retention-class maintenance occupies the one reserved position.
    let occupying = client
        .admit_maintenance(
            deadline(),
            jobs::Operation::AuditOnce(
                "occupying-maintenance".into(),
                arc_storage::audit::Event {
                    class: arc_storage::audit::Class::DaemonStarted,
                    severity: arc_storage::audit::Severity::Info,
                    entity_id: None,
                    payload_redacted: None,
                    created_at_ms: 1,
                },
            ),
        )
        .unwrap();

    let mut recorder = Recorder::new();
    recorder.observe("memory", Observation::Elevated("critical"), 7);
    assert!(recorder.flush(&client).await);
    // Deferred, kept, backed off, and never a client rejection.
    assert_eq!(recorder.pending(), 1);
    assert_eq!(rejected(&metrics), client_rejections);
    let now = Instant::now();
    assert!(recorder.next_attempt(now).unwrap() > now, "no back-off");
    // A level that returns to Normal does not discard the deferred row.
    recorder.observe("memory", Observation::Normal, 8);
    recorder.observe("disk", Observation::Unknown, 8);
    assert_eq!(recorder.pending(), 1);

    release.send(()).unwrap();
    assert_eq!(active.receive().await.unwrap().integrity_check, "ok");
    for ticket in queued {
        assert_eq!(ticket.receive().await.unwrap().integrity_check, "ok");
    }
    assert!(matches!(
        occupying.receive_value().await,
        Ok(crate::db_worker::DbValue::Lifecycle(_))
    ));
    drain(&mut recorder, &client).await;
    let rows = database.rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].1, "memory");
    assert_eq!(
        rows[0].2,
        serde_json::json!({"resource":"memory","level":"critical","source":"meter"})
    );
    // The writer still serves clients, and maintenance never counted.
    assert_eq!(
        client
            .try_doctor(deadline())
            .unwrap()
            .receive()
            .await
            .unwrap()
            .integrity_check,
        "ok"
    );
    assert_eq!(rejected(&metrics), client_rejections);
    worker
        .shutdown(tokio::time::Instant::now() + Duration::from_secs(5))
        .await
        .unwrap();
}

/// A retry of a row whose earlier attempt committed adds no second row, and
/// only a changed elevated level is a new row.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn retried_pressure_rows_are_written_once_per_transition() {
    let database = Database::new();
    let (mut worker, _metrics, _started, release) = start(&database);
    release.send(()).unwrap();
    let client = worker.client();
    let event = || arc_storage::audit::Event {
        class: arc_storage::audit::Class::ResourcePressure,
        severity: arc_storage::audit::Severity::Warn,
        entity_id: Some("disk".into()),
        payload_redacted: Some(
            serde_json::json!({"resource":"disk","level":"warning","source":"meter"}),
        ),
        created_at_ms: 3,
    };
    for _ in 0..2 {
        audit::append_maintenance(&client, "rp-once", event(), deadline())
            .await
            .unwrap();
    }
    assert_eq!(database.rows().len(), 1);
    let mut recorder = Recorder::new();
    for observation in [
        Observation::Elevated("warning"),
        Observation::Elevated("warning"),
        Observation::Elevated("critical"),
        Observation::Unknown,
        Observation::Elevated("critical"),
    ] {
        recorder.observe("disk", observation, 4);
    }
    assert_eq!(recorder.pending(), 2);
    drain(&mut recorder, &client).await;
    let levels: Vec<_> = database
        .rows()
        .into_iter()
        .map(|row| row.2["level"].clone())
        .collect();
    assert_eq!(levels, ["warning", "warning", "critical"]);
    worker
        .shutdown(tokio::time::Instant::now() + Duration::from_secs(5))
        .await
        .unwrap();
}
