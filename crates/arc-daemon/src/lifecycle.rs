//! One supervisor owns admission, handler retention, SQLite and socket cleanup.

use crate::{
    accept_recovery::{Acceptor, Recovery},
    admission::{Handlers, Requests},
    connection::{self, DoctorOutcome},
    db_worker::{DbClient, DbError, DbWorker},
    limits::RuntimeLimits,
    runtime_metrics::{Counter, Gauge, RuntimeMetrics},
    runtime_report::{self, RuntimeReport},
    server,
};
use std::{
    error::Error,
    fs,
    io::{self, Write},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    sync::Arc,
};
use tokio::{
    signal::unix::{signal, SignalKind},
    time::Instant,
};

pub(crate) async fn supervise(
    socket: PathBuf,
    limits: RuntimeLimits,
    metrics: Arc<RuntimeMetrics>,
    worker: DbWorker,
) -> Result<(), Box<dyn Error>> {
    supervise_with_acceptor(socket, limits, metrics, worker, Acceptor::default()).await
}

pub(crate) async fn supervise_with_acceptor(
    socket: PathBuf,
    limits: RuntimeLimits,
    metrics: Arc<RuntimeMetrics>,
    worker: DbWorker,
    acceptor: Acceptor,
) -> Result<(), Box<dyn Error>> {
    supervise_with_report(
        socket,
        limits,
        metrics,
        worker,
        acceptor,
        RuntimeReport::from_env(),
    )
    .await
}

pub(crate) async fn supervise_with_report(
    socket: PathBuf,
    limits: RuntimeLimits,
    metrics: Arc<RuntimeMetrics>,
    worker: DbWorker,
    acceptor: Acceptor,
    report: io::Result<RuntimeReport>,
) -> Result<(), Box<dyn Error>> {
    supervise_with_source(socket, limits, metrics, worker, acceptor, report, None).await
}

pub(crate) async fn supervise_with_source(
    socket: PathBuf,
    limits: RuntimeLimits,
    metrics: Arc<RuntimeMetrics>,
    mut worker: DbWorker,
    mut acceptor: Acceptor,
    report: io::Result<RuntimeReport>,
    supplied_meter: Option<arc_meter::MeterWorker>,
) -> Result<(), Box<dyn Error>> {
    // Held until this supervisor returns; see the module for their meaning.
    let (mut fairness, mut hook_event, mut capabilities) = (None, None, Vec::new());
    // Startup failures still close and join the worker before returning.
    let startup = (|| -> Result<_, Box<dyn Error>> {
        limits.validate()?;
        let handlers = Handlers::new(&limits, Arc::clone(&metrics))?;
        let requests = Requests::new(&limits, Arc::clone(&metrics))?;
        let terminate = signal(SignalKind::terminate())?;
        let interrupt = signal(SignalKind::interrupt())?;
        let report = report?;
        let listener = server::bind_socket(&socket)?;
        let owned_socket = OwnedSocket::new(socket)?;
        fairness = fairness_advertisement::advertise(&owned_socket.path);
        // The duplicate reply of `arc_storage::hook_event` is sent only to an
        // enqueue that carried a key, and a key only follows this lock.
        hook_event = fairness_advertisement::advertise_named(
            &owned_socket.path,
            arc_ipc::traffic::hook_event::ADVERTISEMENT,
        );
        capabilities = capability_advertisement::advertise(&owned_socket.path);
        // The full Sweeper is always off. The bounded Reaper is named only
        // when the operator explicitly selected it.
        let reaper = match crate::reaper::Policy::current() {
            Ok(Some(_)) => " Process Reaper on.",
            _ => "",
        };
        Ok((
            handlers,
            requests,
            terminate,
            interrupt,
            report,
            listener,
            owned_socket,
            reaper,
        ))
    })();
    let (
        mut handlers,
        requests,
        mut terminate,
        mut interrupt,
        report,
        listener,
        mut owned_socket,
        reaper_label,
    ) = match startup {
        Ok(startup) => startup,
        Err(error) => {
            worker.begin_shutdown();
            worker
                .shutdown(Instant::now() + limits.shutdown_timeout)
                .await?;
            return Err(error);
        }
    };
    let _advertisements = (fairness, hook_event, capabilities);
    let profile = match std::env::var_os("ARC_IPC_PROFILE").as_deref() {
        Some(value) if value == "test" => "test",
        _ => "default",
    };
    let mut recovery = Recovery::default();
    let client = worker.client();
    record_lifecycle(
        &client,
        arc_storage::audit::Class::DaemonStarted,
        None,
        Instant::now()
            + limits
                .db_response_timeout
                .min(RuntimeLimits::default().db_response_timeout),
    )
    .await;
    let sweeper = crate::sweep::startup_health(&client, &limits).await;
    println!(
        "arc-daemon ready. Socket: {}. Protocol: 1. {sweeper}{reaper_label}",
        owned_socket.path.display()
    );
    if let Err(error) = io::stdout().flush() {
        worker.begin_shutdown();
        worker
            .shutdown(Instant::now() + limits.shutdown_timeout)
            .await?;
        return Err(error.into());
    }
    let supplied = supplied_meter.inspect(|meter| meter_cadence::bind(meter, &client));
    let mut meter = supplied.or_else(|| crate::meter::start(|| meter_cadence::hook(&client)));
    let meter_started = meter.is_some();
    if let Some(meter) = &meter {
        client.bind_meter(meter.activity());
        client.bind_observation(meter.reader());
    }
    let retention = crate::db_worker::retention::start(&client);
    let meter_reader = meter.as_ref().map(arc_meter::MeterWorker::reader);
    let pressure_audit = resource_audit::start(&client, meter_reader.clone());
    let reaper = crate::reaper::start(&client);
    let (reason, accept_error) = loop {
        handlers.reap_ready();
        tokio::select! {
            biased;
            _ = terminate.recv() => break ("SIGTERM", None),
            _ = interrupt.recv() => break ("SIGINT", None),
            _ = handlers.join_next(), if handlers.len() != 0 => {},
            accepted = async {
                if let Some(at) = recovery.retry_at {
                    tokio::time::sleep_until(at).await;
                }
                acceptor.accept(&listener).await
            } => {
                match accepted {
                    Ok(stream) => {
                        recovery.accepted();
                        let limits = limits.clone();
                        let requests = requests.clone();
                        let metrics = Arc::clone(&metrics);
                        let client = client.clone();
                        let jobs_client = client.clone();
                        let traffic_client = client.clone();
                        let meter_client = client.clone();
                        let policy_client = client.clone();
                        let audit_client = client.clone();
                        let audit: connection::audit_handler::Handler = Arc::new(move |event, deadline| {
                            let client = audit_client.clone();
                            Box::pin(async move { crate::db_worker::audit::append(&client, event, deadline).await })
                        });
                        let meter_reader = meter_reader.clone();
                        let reaper = reaper.as_ref().map(crate::reaper::Reaper::handler);
                        let job_meter: crate::job_meter_dispatch::Handler = Arc::new(move |input, peer, deadline| {
                            Box::pin(crate::db_worker::job_meter::handle(meter_client.clone(), input, peer, deadline))
                        });
                        let policy: connection::policy_dispatch::Handler = Arc::new(move |input, peer, deadline| {
                            Box::pin(crate::db_worker::policy::handle(policy_client.clone(), input, peer, deadline))
                        });
                        handlers.try_spawn(stream, move |stream| {
                            connection::handle_with_audit(
                                stream, limits, requests, metrics,
                                move |deadline| doctor(client.clone(), deadline),
                                move |input, deadline| crate::db_worker::jobs::handle(jobs_client.clone(), input, deadline),
                                (move |input, peer, deadline| crate::db_worker::traffic::handle(traffic_client.clone(), input, peer, deadline), meter_reader, Some(job_meter)), Some(policy), reaper, Some(audit),
                            )
                        });
                    }
                    Err(error) => {
                        if !recovery.failed(&error) {
                            break ("accept_error", Some(error));
                        }
                        acceptor.retrying(&recovery);
                    }
                }
            }
        }
    };
    let shutdown_during_backoff = recovery.retry_at.is_some_and(|at| Instant::now() < at);
    let started = Instant::now();
    let deadline = started + limits.shutdown_timeout;
    drop(listener);
    if let Some(meter) = &meter {
        meter.begin_shutdown();
    }
    if let Some(reaper) = reaper {
        reaper.shutdown().await;
    }
    if let Some(pressure_audit) = pressure_audit {
        pressure_audit.abort();
        let _ = pressure_audit.await;
    }
    // Leave part of the original deadline for handler cancellation and the
    // worker join. Audit failure never prevents the normal shutdown path.
    let audit_budget = deadline.saturating_duration_since(Instant::now()) / 2;
    let audit_deadline = Instant::now() + audit_budget.min(limits.db_response_timeout);
    record_lifecycle(
        &client,
        arc_storage::audit::Class::DaemonStopped,
        Some(reason),
        audit_deadline,
    )
    .await;
    worker.begin_shutdown();
    // Both resources use the same absolute deadline; no stage renews it.
    let handler_result = handlers.shutdown(deadline).await;
    let worker_result = worker.shutdown(deadline).await;
    let meter_result = match &mut meter {
        Some(meter) => meter.shutdown(deadline).await,
        None => Ok(()),
    };
    let cleanup_result = owned_socket.remove();
    let snapshot = metrics.snapshot();
    let handlers_reaped = handlers.len() == 0
        && snapshot.counter(Counter::HandlersSpawned) == snapshot.counter(Counter::HandlersReaped);
    let worker_joined = worker_result.as_ref().is_ok_and(|exit| exit.worker_joined);
    let connection_closed = worker_result
        .as_ref()
        .is_ok_and(|exit| exit.connection_closed);
    let gauges_zero = Gauge::ALL
        .iter()
        .all(|gauge| snapshot.gauge(*gauge).current == 0)
        && snapshot.tracked_tasks.current == 0;
    let accounted = handlers_reaped
        && worker_joined
        && connection_closed
        && gauges_zero
        && snapshot.counter(Counter::WorkerStarted) == 1
        && snapshot.counter(Counter::WorkerJoined) == 1;
    let mut supervisor = recovery.json();
    supervisor["shutdown_during_backoff"] = shutdown_during_backoff.into();
    let final_report = serde_json::json!({
        "event": "ipc_shutdown", "reason": reason,
        "profiles": {"ipc": profile}, "limits": runtime_report::configuration(&limits),
        "shutdown_elapsed_ms": started.elapsed().as_millis(),
        "deadline_met": Instant::now() <= deadline,
        "handlers_remaining": handlers.len(),
        "handlers_reaped": handlers_reaped, "worker_joined": worker_joined,
        "connection_closed": connection_closed, "gauges_zero": gauges_zero,
        "socket_removed": cleanup_result.is_ok(), "accounted": accounted,
        "accept_error_os_code": accept_error.as_ref().and_then(io::Error::raw_os_error),
        "meter": { "started": meter_started, "shutdown_ok": meter_result.is_ok() },
        "metrics": snapshot.json(), "supervisor": supervisor,
        "retention": retention.as_ref().map(crate::db_worker::retention::Retention::json),
    });
    // Serialization and I/O failures cannot bypass cancellation, join or cleanup.
    let report_result = report.finish(&final_report, deadline);
    handler_result?;
    worker_result?;
    cleanup_result?;
    report_result?;
    if !accounted || Instant::now() > deadline {
        return Err(io::Error::other("IPC shutdown accounting or deadline failed").into());
    }
    if let Some(error) = accept_error {
        return Err(error.into());
    }
    Ok(())
}

async fn record_lifecycle(
    client: &DbClient,
    class: arc_storage::audit::Class,
    reason: Option<&'static str>,
    deadline: Instant,
) {
    let Some(created_at_ms) = arc_ipc::locality::now_ms() else {
        return;
    };
    let event = arc_storage::audit::Event {
        class,
        severity: arc_storage::audit::Severity::Info,
        entity_id: None,
        payload_redacted: reason.map(|reason| serde_json::json!({"reason": reason})),
        created_at_ms,
    };
    let _ = tokio::time::timeout_at(
        deadline,
        crate::db_worker::audit::append(client, event, deadline.into_std()),
    )
    .await;
}

#[cfg(test)]
mod audit_deadline_tests {
    use super::*;
    use std::{num::NonZeroUsize, sync::mpsc, time::Duration};

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_blocked_audit_does_not_prevent_worker_shutdown() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        let limits = RuntimeLimits::default();
        let metrics = Arc::new(RuntimeMetrics::new(&limits));
        let (started, reached) = mpsc::sync_channel(1);
        let (_release, held) = mpsc::sync_channel(1);
        let mut worker = crate::db_worker::start_with_test_hooks(
            connection,
            crate::db_worker::DbConfig {
                queue_capacity: NonZeroUsize::new(2).unwrap(),
                busy_timeout: limits.db_busy_timeout,
                execution_timeout: limits.db_execution_timeout,
            },
            metrics,
            crate::db_worker::WorkerTestHooks {
                started,
                release: held,
            },
        )
        .unwrap();
        let client = worker.client();
        let audit = tokio::spawn(async move {
            record_lifecycle(
                &client,
                arc_storage::audit::Class::DaemonStarted,
                None,
                Instant::now() + Duration::from_millis(100),
            )
            .await;
        });
        reached
            .recv_timeout(Duration::from_secs(60))
            .expect("audit reached writer gate");
        audit.await.unwrap();
        worker.begin_shutdown();
        assert!(worker
            .shutdown(Instant::now() + limits.shutdown_timeout)
            .await
            .is_ok());
    }
}

pub(crate) async fn doctor(client: DbClient, deadline: std::time::Instant) -> DoctorOutcome {
    let result = match client.try_doctor(deadline) {
        Ok(ticket) => ticket.receive().await,
        Err(error) => Err(error),
    };
    match result {
        Ok(report) => DoctorOutcome::Ready(report),
        Err(error) => database_failure(error),
    }
}

fn database_failure(error: DbError) -> DoctorOutcome {
    match error {
        DbError::Sql(rusqlite::Error::SqliteFailure(error, _))
            if matches!(
                error.code,
                rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
            ) =>
        {
            DoctorOutcome::IntegrityFailed
        }
        // Operational, resource and unexpected errors establish unavailability,
        // not corruption. Failed integrity/schema reports are checked by dispatch.
        _ => DoctorOutcome::Busy,
    }
}

/// Remove only the socket inode this supervisor bound, including startup errors.
struct OwnedSocket {
    path: PathBuf,
    identity: (u64, u64),
    removed: bool,
}

impl OwnedSocket {
    fn new(path: PathBuf) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(&path)?;
        Ok(Self {
            path,
            identity: (metadata.dev(), metadata.ino()),
            removed: false,
        })
    }

    fn remove(&mut self) -> io::Result<()> {
        match fs::symlink_metadata(&self.path) {
            Ok(metadata) if (metadata.dev(), metadata.ino()) == self.identity => {
                fs::remove_file(&self.path)?;
            }
            Ok(_) => return Err(io::Error::other("IPC socket changed during service")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        self.removed = true;
        Ok(())
    }
}

impl Drop for OwnedSocket {
    fn drop(&mut self) {
        if !self.removed {
            let _ = self.remove();
        }
    }
}

#[path = "capability_advertisement.rs"]
mod capability_advertisement;
#[path = "traffic_fairness_advertisement.rs"]
mod fairness_advertisement;
#[path = "job_process_meter.rs"]
mod job_process_meter;
#[path = "meter_cadence.rs"]
mod meter_cadence;
#[path = "process_attribution.rs"]
mod process_attribution;
#[path = "resource_audit.rs"]
mod resource_audit;

#[cfg(test)]
#[path = "database_failure_tests.rs"]
mod failure_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_contention_and_unavailability_are_not_integrity_failures() {
        for code in [
            rusqlite::ffi::SQLITE_BUSY,
            rusqlite::ffi::SQLITE_LOCKED,
            rusqlite::ffi::SQLITE_INTERRUPT,
        ] {
            assert!(matches!(
                database_failure(DbError::Sql(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(code),
                    None
                ))),
                DoctorOutcome::Busy
            ));
        }
        for error in [
            DbError::Busy,
            DbError::Stopping,
            DbError::Cancelled,
            DbError::Deadline,
            DbError::WorkerLost,
            DbError::ShutdownDeadline,
            DbError::Io(io::Error::other("worker failed")),
        ] {
            assert!(matches!(database_failure(error), DoctorOutcome::Busy));
        }
        assert!(matches!(
            database_failure(DbError::Sql(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                None
            ))),
            DoctorOutcome::IntegrityFailed
        ));
    }
}
