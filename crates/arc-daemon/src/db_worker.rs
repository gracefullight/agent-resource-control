//! One owned SQLite thread, a finite queue, and cancellation tied to tickets.

#[path = "db_worker/attribution.rs"]
pub(crate) mod attribution;
#[path = "db_worker/audit.rs"]
pub(crate) mod audit;
#[path = "db_worker/disk_pressure.rs"]
pub(crate) mod disk_pressure;
#[path = "db_worker/execution.rs"]
mod execution;
#[path = "db_worker/footprint.rs"]
pub(crate) mod footprint;
#[path = "db_worker/governor.rs"]
pub(crate) mod governor;
#[path = "db_worker/job_meter.rs"]
pub(crate) mod job_meter;
#[path = "db_worker/jobs.rs"]
pub(crate) mod jobs;
#[path = "db_worker/learning_tuning.rs"]
pub(crate) mod learning_tuning;
#[cfg(test)]
#[path = "db_worker/meter_tests.rs"]
mod meter_tests;
#[path = "db_worker/observation.rs"]
mod observation;
#[path = "db_worker/outstanding.rs"]
mod outstanding;
#[cfg(test)]
#[path = "db_worker/plugin_switch_tests.rs"]
mod plugin_switch_tests;
#[path = "db_worker/policy.rs"]
pub(crate) mod policy;
#[path = "db_worker/pressure_alert.rs"]
pub(crate) mod pressure_alert;
#[path = "reaper/store.rs"]
pub(crate) mod reaper_store;
#[path = "db_worker/resource_samples.rs"]
pub(crate) mod resource_samples;
#[path = "retention.rs"]
pub(crate) mod retention;
#[path = "db_worker/start_rate.rs"]
mod start_rate;
#[cfg(test)]
#[path = "db_worker/test_database.rs"]
pub(crate) mod test_database;
#[cfg(test)]
#[path = "db_worker/tests.rs"]
mod tests;
#[path = "db_worker/traffic.rs"]
pub(crate) mod traffic;

use arc_ipc::DoctorReport;
use rusqlite::{Connection, InterruptHandle};
use std::{
    fmt, io,
    num::NonZeroUsize,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle, Thread},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot, OwnedSemaphorePermit, Semaphore};

use crate::runtime_metrics::{Counter, Gauge, GaugeGuard, RuntimeMetrics};

#[allow(dead_code)] // Called only from the explicit native recovery fixture.
pub(crate) fn install_fixture_before_commit(callback: fn()) {
    execution::install_fixture_before_commit(callback);
}

pub(crate) struct DbConfig {
    pub queue_capacity: NonZeroUsize,
    pub busy_timeout: Duration,
    pub execution_timeout: Duration,
}

#[derive(Debug)]
pub(crate) enum DbError {
    Busy,
    Stopping,
    Cancelled,
    Deadline,
    WorkerLost,
    ShutdownDeadline,
    Sql(rusqlite::Error),
    Migration(arc_storage::MigrationError),
    Io(io::Error),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Busy => "database queue or lock is busy",
            Self::Stopping => "database worker is stopping",
            Self::Cancelled => "database request cancelled",
            Self::Deadline => "database request deadline expired",
            Self::WorkerLost => "database worker terminated unexpectedly",
            Self::ShutdownDeadline => "database worker shutdown deadline expired",
            Self::Migration(_) => "database assessment failed",
            Self::Sql(_) => "database operation failed",
            Self::Io(_) => "database worker startup failed",
        })
    }
}

impl std::error::Error for DbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sql(error) => Some(error),
            Self::Migration(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

pub(crate) struct DbWorker {
    client: DbClient,
    interrupt: InterruptHandle,
    thread: Option<JoinHandle<Result<(), DbError>>>,
    closed: bool,
}

#[derive(Clone)]
pub(crate) struct DbClient {
    sender: mpsc::Sender<Job>,
    queue_slots: Arc<Semaphore>,
    shared: Arc<Shared>,
    thread: Thread,
    metrics: Arc<RuntimeMetrics>,
}

pub(crate) struct DbTicket {
    reply: oneshot::Receiver<Result<DbValue, DbError>>,
    cancelled: Arc<AtomicBool>,
    deadline: Instant,
    metrics: Arc<RuntimeMetrics>,
}

pub(crate) struct DbExit {
    pub connection_closed: bool,
    pub worker_joined: bool,
}

struct Shared {
    stopping: AtomicBool,
    active: Mutex<Option<execution::Active>>,
    meter: Mutex<MeterActivity>,
    observation: observation::Observations,
    outstanding: Arc<outstanding::Tracker>,
}

struct MeterActivity {
    active: bool,
    sink: Option<arc_meter::Activity>,
}

pub(crate) enum DbValue {
    Doctor(DoctorReport),
    Lifecycle(Box<jobs::Value>),
}

struct Job {
    operation: Option<jobs::Operation>,
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
    reply: oneshot::Sender<Result<DbValue, DbError>>,
    queued: Option<GaugeGuard>,
    queue_slot: Option<OwnedSemaphorePermit>,
    _outstanding: Option<outstanding::Guard>,
}

impl DbWorker {
    pub(crate) fn start(
        connection: Connection,
        config: DbConfig,
        metrics: Arc<RuntimeMetrics>,
    ) -> Result<Self, DbError> {
        Self::start_inner(connection, config, metrics, execution::Hooks::default())
    }

    fn start_inner(
        mut connection: Connection,
        config: DbConfig,
        metrics: Arc<RuntimeMetrics>,
        hooks: execution::Hooks,
    ) -> Result<Self, DbError> {
        if config.queue_capacity.get() > tokio::sync::Semaphore::MAX_PERMITS
            || config.busy_timeout.is_zero()
            || config.busy_timeout.as_millis() > i32::MAX as u128
            || config.execution_timeout < config.busy_timeout
            || Instant::now()
                .checked_add(config.execution_timeout)
                .is_none()
        {
            return Err(DbError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid database limits",
            )));
        }
        let shared = Arc::new(Shared {
            stopping: AtomicBool::new(false),
            active: Mutex::new(None),
            observation: observation::Observations::default(),
            outstanding: Arc::new(outstanding::Tracker::default()),
            meter: Mutex::new(MeterActivity {
                active: crate::meter::active_jobs(&connection),
                sink: None,
            }),
        });
        // Replace storage startup's five-second wait before announcing readiness.
        connection
            .busy_timeout(config.busy_timeout)
            .map_err(DbError::Sql)?;
        execution::install_progress(&mut connection, Arc::clone(&shared))?;
        execution::install_commit(&mut connection, Arc::clone(&shared))?;
        execution::install_busy(
            &mut connection,
            Arc::clone(&shared),
            config.busy_timeout,
            &hooks,
        )?;
        let interrupt = connection.get_interrupt_handle();
        let capacity = config.queue_capacity.get();
        // Reserve one additional FIFO position for the daemon's retention
        // schedule. Client admission remains bounded by queue_slots.
        let (sender, receiver) = mpsc::channel(
            capacity
                .saturating_add(1)
                .min(tokio::sync::Semaphore::MAX_PERMITS),
        );
        let worker_shared = Arc::clone(&shared);
        let worker_metrics = Arc::clone(&metrics);
        let thread = thread::Builder::new()
            .name("arc-sqlite".into())
            .spawn(move || {
                worker_metrics.increment(Counter::WorkerStarted);
                execution::run(
                    connection,
                    receiver,
                    worker_shared,
                    worker_metrics,
                    config,
                    hooks,
                )
            })
            .map_err(DbError::Io)?;
        let client = DbClient {
            sender,
            queue_slots: Arc::new(Semaphore::new(capacity)),
            shared,
            thread: thread.thread().clone(),
            metrics,
        };
        Ok(Self {
            client,
            interrupt,
            thread: Some(thread),
            closed: false,
        })
    }

    pub(crate) fn client(&self) -> DbClient {
        self.client.clone()
    }

    pub(crate) fn begin_shutdown(&mut self) {
        self.client.shared.stopping.store(true, Ordering::Release);
        self.interrupt.interrupt();
        self.client.thread.unpark();
    }

    pub(crate) async fn shutdown(
        &mut self,
        deadline: tokio::time::Instant,
    ) -> Result<DbExit, DbError> {
        self.begin_shutdown();
        while let Some(handle) = self.thread.as_ref() {
            if handle.is_finished() {
                let result = self.thread.take().expect("observed worker handle").join();
                self.client.metrics.increment(Counter::WorkerJoined);
                result.map_err(|_| DbError::WorkerLost)??;
                self.closed = true;
                break;
            }
            if tokio::time::Instant::now() >= deadline {
                // Keep ownership: a caller can retry shutdown and inspect failure.
                return Err(DbError::ShutdownDeadline);
            }
            tokio::time::sleep_until(
                deadline.min(tokio::time::Instant::now() + Duration::from_millis(1)),
            )
            .await;
        }
        if !self.closed {
            return Err(DbError::WorkerLost);
        }
        Ok(DbExit {
            connection_closed: self.closed,
            worker_joined: self.thread.is_none(),
        })
    }
}

impl Drop for DbWorker {
    fn drop(&mut self) {
        // Last-resort cleanup for startup/supervisor errors. Normal shutdown uses
        // the deadline-aware method and must report any failure before dropping.
        self.begin_shutdown();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
            self.client.metrics.increment(Counter::WorkerJoined);
        }
    }
}

impl DbClient {
    pub(crate) fn bind_observation(&self, reader: arc_meter::SnapshotReader) {
        self.shared.observation.replace(reader);
    }
    pub(crate) fn bind_meter(&self, activity: arc_meter::Activity) {
        let mut meter = self.shared.meter.lock().unwrap_or_else(|e| e.into_inner());
        activity.set_active(meter.active);
        meter.sink = Some(activity);
    }

    pub(crate) fn try_doctor(&self, deadline: Instant) -> Result<DbTicket, DbError> {
        let result = self.admit(deadline, None);
        if result.is_err() {
            self.metrics.increment(Counter::DbRejected);
        }
        result
    }

    pub(crate) fn try_job(
        &self,
        deadline: Instant,
        operation: jobs::Operation,
    ) -> Result<DbTicket, DbError> {
        let result = self.admit(deadline, Some(operation));
        if result.is_err() {
            self.metrics.increment(Counter::DbRejected);
        }
        result
    }

    fn admit(
        &self,
        deadline: Instant,
        operation: Option<jobs::Operation>,
    ) -> Result<DbTicket, DbError> {
        self.admit_inner(deadline, operation, false)
    }

    fn admit_retention(
        &self,
        deadline: Instant,
        operation: jobs::Operation,
    ) -> Result<DbTicket, DbError> {
        self.admit_maintenance(deadline, operation)
    }

    /// The daemon's own maintenance writes (retention, the resource pressure
    /// audit) share the one reserved FIFO position: no client queue slot is
    /// taken and a refusal is not a client `DbRejected`. `Busy` means that
    /// position is occupied; the caller backs off and retries.
    pub(crate) fn admit_maintenance(
        &self,
        deadline: Instant,
        operation: jobs::Operation,
    ) -> Result<DbTicket, DbError> {
        self.admit_inner(deadline, Some(operation), true)
    }

    fn admit_inner(
        &self,
        deadline: Instant,
        operation: Option<jobs::Operation>,
        internal: bool,
    ) -> Result<DbTicket, DbError> {
        if self.shared.stopping.load(Ordering::Acquire) {
            return Err(DbError::Stopping);
        }
        if Instant::now() >= deadline {
            return Err(DbError::Deadline);
        }
        // Keep queue ownership through dequeue accounting: mpsc releases its
        // slot before the received job's queue gauge can be dropped.
        let queue_slot = if internal {
            None
        } else {
            Some(
                Arc::clone(&self.queue_slots)
                    .try_acquire_owned()
                    .map_err(|_| DbError::Busy)?,
            )
        };
        if self.shared.stopping.load(Ordering::Acquire) {
            return Err(DbError::Stopping);
        }
        let permit = self.sender.try_reserve().map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => DbError::Busy,
            mpsc::error::TrySendError::Closed(_) => DbError::WorkerLost,
        })?;
        let (reply, receiver) = oneshot::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        // Queue and outstanding gauges count client requests against their
        // configured slots. Maintenance uses the extra position and is still
        // counted by DbExecuting while its SQL runs.
        permit.send(Job {
            operation,
            deadline,
            cancelled: Arc::clone(&cancelled),
            reply,
            queued: (!internal).then(|| self.metrics.enter(Gauge::DbQueued, 1)),
            queue_slot,
            _outstanding: (!internal).then(|| self.shared.outstanding.enter(&self.metrics)),
        });
        self.thread.unpark();
        Ok(DbTicket {
            reply: receiver,
            cancelled,
            deadline,
            metrics: Arc::clone(&self.metrics),
        })
    }
}

impl DbTicket {
    pub(crate) async fn receive(self) -> Result<DoctorReport, DbError> {
        match self.receive_value().await? {
            DbValue::Doctor(report) => Ok(report),
            _ => Err(DbError::WorkerLost),
        }
    }

    pub(crate) async fn receive_value(mut self) -> Result<DbValue, DbError> {
        match tokio::time::timeout_at(
            tokio::time::Instant::from_std(self.deadline),
            &mut self.reply,
        )
        .await
        {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(DbError::WorkerLost),
            Err(_) => {
                self.metrics.increment(Counter::DbTimeouts);
                Err(DbError::Deadline)
            }
        }
    }
}

impl Drop for DbTicket {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

#[cfg(test)]
pub(crate) struct WorkerTestHooks {
    pub started: std::sync::mpsc::SyncSender<()>,
    pub release: std::sync::mpsc::Receiver<()>,
}

#[cfg(test)]
pub(crate) fn start_with_test_hooks(
    connection: Connection,
    config: DbConfig,
    metrics: Arc<RuntimeMetrics>,
    hooks: WorkerTestHooks,
) -> Result<DbWorker, DbError> {
    DbWorker::start_inner(connection, config, metrics, execution::Hooks::gate(hooks))
}
