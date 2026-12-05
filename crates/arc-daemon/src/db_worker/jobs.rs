//! Lifecycle operations share the diagnostic queue, limits and cancellation.
use super::{DbClient, DbValue};
use arc_ipc::jobs::{
    CompleteRequest, CompleteResult, JobId, JobSnapshot, LifecycleRequest, StartRequest,
    StartResult, StatusRequest, StatusResult,
};
use arc_storage::jobs::{self, JobError, ReconcileEvidence, ReconcileResult, StartEvidence};
use std::{
    sync::OnceLock,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub(crate) enum Operation {
    #[allow(dead_code)] // Reserved for the audit lanes.
    Audit(arc_storage::audit::Event),
    /// A maintenance audit row with a stable id, written at most once.
    AuditOnce(String, arc_storage::audit::Event),
    Start(StartRequest, StartEvidence, u64),
    Complete(CompleteRequest),
    Get(JobId),
    Recent,
    Reconcile(ReconcileEvidence),
    Request(arc_ipc::request::StageRequest, u64),
    Traffic(super::traffic::Operation),
    Meter(super::job_meter::Operation),
    Policy(super::policy::Operation),
    Governor(super::governor::Operation),
    Reaper(super::reaper_store::Operation),
    #[allow(dead_code)] // Lane A.
    ResourceSamples(super::resource_samples::Operation),
    #[allow(dead_code)] // Lane C.
    Retention(super::retention::Operation),
    #[allow(dead_code)] // Lane A.
    Attribution(super::attribution::Operation),
    #[allow(dead_code)] // Lane B.
    Footprint(super::footprint::Operation),
    /// Phase 3 sweep and usage-statistics work (`crate::sweep`): one bounded
    /// closure on this writer; no filesystem walk or Docker call inside it.
    Sweep(SweepWork),
    /// An operation whose own commit may make a footprint reading due,
    /// with the readings taken before it was submitted.
    Watched(
        Box<Operation>,
        arc_ipc::jobs::JobId,
        super::footprint::Bound,
    ),
}
pub(crate) enum Value {
    #[allow(dead_code)] // Consumed by the audit lanes.
    Audit(Result<(), JobError>),
    Start(Result<StartResult, JobError>),
    Complete(Result<CompleteResult, JobError>),
    Get(Result<Option<JobSnapshot>, JobError>),
    Status(Result<StatusResult, JobError>),
    Reconcile(Result<ReconcileResult, JobError>),
    Request(Result<arc_ipc::request::StagesResult, JobError>),
    Traffic(super::traffic::Value),
    Meter(super::job_meter::Value),
    Policy(Result<super::policy::Value, JobError>),
    Governor(Result<super::governor::Value, JobError>),
    Reaper(super::reaper_store::Value),
    #[allow(dead_code)] // Lane A.
    ResourceSamples(super::resource_samples::Value),
    #[allow(dead_code)] // Lane C.
    Retention(super::retention::Value),
    #[allow(dead_code)] // Lane A.
    Attribution(super::attribution::Value),
    #[allow(dead_code)] // Lane B.
    Footprint(super::footprint::Value),
    Sweep(Box<dyn std::any::Any + Send>),
    Watched(Box<Value>, Option<arc_storage::footprint::Point>),
}
pub(crate) type SweepWork =
    Box<dyn FnOnce(&mut rusqlite::Connection) -> Box<dyn std::any::Any + Send> + Send>;
static TIME_SOURCE: OnceLock<fn() -> u64> = OnceLock::new();

// Only the native fixture installs a source. The resident daemon always uses
// the system clock; this seam does not read caller input or environment.
#[allow(dead_code)]
pub(crate) fn install_fixture_time_source(source: fn() -> u64) {
    assert!(TIME_SOURCE.set(source).is_ok());
}

pub(crate) fn now() -> u64 {
    if let Some(source) = TIME_SOURCE.get() {
        return source();
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
/// Fixture-only writer whose gate holds the first diagnostic (`doctor`),
/// after earlier writes such as the startup `daemon.started` audit commit.
#[cfg(test)]
pub(crate) fn start_with_doctor_gate(
    connection: rusqlite::Connection,
    config: super::DbConfig,
    metrics: std::sync::Arc<crate::runtime_metrics::RuntimeMetrics>,
    hooks: super::WorkerTestHooks,
) -> Result<super::DbWorker, super::DbError> {
    super::DbWorker::start_inner(
        connection,
        config,
        metrics,
        super::execution::Hooks {
            doctor_gate: Some(hooks),
            ..Default::default()
        },
    )
}
#[cfg(test)]
pub(crate) fn execute(connection: &mut rusqlite::Connection, op: Operation) -> Value {
    execute_observed(connection, op, None)
}
pub(crate) fn execute_observed(
    connection: &mut rusqlite::Connection,
    op: Operation,
    reader: Option<&super::observation::Observations>,
) -> Value {
    // The marks are read and the readings bound on this writer immediately
    // around the operation, so no other request can commit between them.
    if let Operation::Watched(operation, job, bound) = op {
        let before = super::footprint::marks(connection, &job);
        let value = execute_observed(connection, *operation, reader);
        let after = super::footprint::marks(connection, &job);
        let due = super::footprint::transition(before, after);
        let point = super::footprint::bind(connection, &job, due, bound);
        return Value::Watched(Box::new(value), point);
    }
    // Queue recovery probes and the lineage lookup are steps of one admission
    // request; its own operation follows on this writer and runs the expiry.
    let step = matches!(
        &op,
        Operation::Traffic(
            super::traffic::Operation::Head
                | super::traffic::Operation::ReconcileQueue(_)
                | super::traffic::Operation::Candidates(_)
                | super::traffic::Operation::Lineage(_)
                | super::traffic::Operation::RecoverUncertain(_)
        ) | Operation::Policy(super::policy::Operation::PluginSwitch(
            crate::connection::plugins_switch_dispatch::Input::Get(_)
        ))
    );
    let value = match op {
        Operation::Audit(event) => Value::Audit(arc_storage::audit::append(connection, &event)),
        Operation::AuditOnce(id, event) => {
            Value::Audit(arc_storage::audit::append_once(connection, &id, &event))
        }
        Operation::Governor(operation) => {
            Value::Governor(super::governor::execute(connection, operation, reader))
        }
        Operation::Start(request, evidence, observed_at_ms) => {
            Value::Start(jobs::start(connection, &request, &evidence, observed_at_ms))
        }
        Operation::Complete(request) => {
            Value::Complete(jobs::complete(connection, &request, now()))
        }
        Operation::Get(id) => Value::Get(jobs::get(connection, &id)),
        Operation::Recent => Value::Status(jobs::recent(connection, now())),
        Operation::Reconcile(evidence) => {
            Value::Reconcile(jobs::apply_observation(connection, &evidence))
        }
        Operation::Request(request, at_ms) => {
            Value::Request(arc_storage::request::apply(connection, &request, at_ms))
        }
        Operation::Traffic(operation) => Value::Traffic(super::traffic::execute_observed(
            connection, operation, reader,
        )),
        Operation::Policy(operation) => {
            Value::Policy(super::policy::execute(connection, operation, reader))
        }
        Operation::Meter(operation) => {
            Value::Meter(super::job_meter::execute(connection, operation))
        }
        Operation::Reaper(operation) => {
            Value::Reaper(super::reaper_store::execute(connection, operation))
        }
        Operation::ResourceSamples(operation) => {
            Value::ResourceSamples(super::resource_samples::execute(connection, operation))
        }
        Operation::Retention(operation) => {
            Value::Retention(super::retention::execute(connection, operation))
        }
        // Each leaf wraps its own reply in `Value::Attribution`/`Value::Footprint`.
        Operation::Attribution(operation) => super::attribution::execute(connection, operation),
        Operation::Footprint(operation) => super::footprint::execute(connection, operation),
        Operation::Sweep(work) => Value::Sweep(work(connection)),
        Operation::Watched(..) => unreachable!("unwrapped above"),
    };
    // Bounded opportunistic expiry shares this connection and its existing
    // cancellation/deadline. Failure never changes a committed request result.
    if !step {
        let _ = arc_storage::job_meter::expire(connection, now());
        let _ = arc_storage::policy::expire(connection, now());
        super::start_rate::after_operation(connection, now());
    }
    value
}
pub(super) async fn call(
    client: &DbClient,
    op: Operation,
    deadline: Instant,
) -> Result<Value, &'static str> {
    let value = client
        .try_job(deadline, op)
        .map_err(|_| arc_ipc::ERROR_DB_BUSY)?
        .receive_value()
        .await
        .map_err(|_| arc_ipc::ERROR_DB_BUSY)?;
    match value {
        DbValue::Lifecycle(value) => Ok(*value),
        _ => Err(arc_ipc::ERROR_DB_BUSY),
    }
}
/// Run one bounded sweep closure on the single writer within `deadline`.
/// `maintenance` work (the daemon's own passes) takes the reserved FIFO
/// position and never a client queue slot or outstanding count.
pub(crate) async fn sweep<T: Send + 'static>(
    client: &DbClient,
    deadline: Instant,
    maintenance: bool,
    work: impl FnOnce(&mut rusqlite::Connection) -> T + Send + 'static,
) -> Result<T, &'static str> {
    let work: SweepWork = Box::new(move |connection| Box::new(work(connection)));
    let value = if maintenance {
        let ticket = client
            .admit_maintenance(deadline, Operation::Sweep(work))
            .map_err(|_| arc_ipc::ERROR_DB_BUSY)?;
        match ticket.receive_value().await {
            Ok(DbValue::Lifecycle(value)) => *value,
            _ => return Err(arc_ipc::ERROR_DB_BUSY),
        }
    } else {
        call(client, Operation::Sweep(work), deadline).await?
    };
    match value {
        Value::Sweep(value) => value
            .downcast::<T>()
            .map(|value| *value)
            .map_err(|_| arc_ipc::ERROR_DB_BUSY),
        _ => Err(arc_ipc::ERROR_DB_BUSY),
    }
}
fn wire<T: serde::Serialize>(
    value: Result<T, JobError>,
) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(value.map_err(JobError::code)?).map_err(|_| arc_ipc::ERROR_DB_BUSY)
}
pub(crate) async fn handle(
    client: DbClient,
    input: LifecycleRequest,
    deadline: Instant,
) -> Result<serde_json::Value, &'static str> {
    match input {
        LifecycleRequest::Start(request) => {
            let _footprint_guard = super::footprint::guard(request.job_id(), deadline).await?;
            // A registration's start reading precedes its evidence and its
            // admission; the writer binds it to the call that creates the job.
            let bound = super::footprint::before_registration(&request, deadline).await?;
            let job_id = request.job_id().clone();
            // Native probes occur before admission; no SQLite ticket is held.
            let observed_at_ms = now();
            let child = match &request {
                StartRequest::Attach { child, .. } => Some(child),
                _ => None,
            };
            let ownership = child.is_none_or(|child| {
                crate::connection::job_ownership::managed_child(child, request.observer())
            });
            let evidence = StartEvidence::gather(&request)
                .with_child_ownership(ownership)
                .with_meter_evidence(super::job_meter::evidence(request.observer(), child));
            let operation = Operation::Start(request, evidence, observed_at_ms);
            match super::footprint::watched(&client, operation, &job_id, bound, deadline).await? {
                (Value::Start(value), _) => wire(value),
                _ => Err(arc_ipc::ERROR_DB_BUSY),
            }
        }
        LifecycleRequest::Complete(request) => {
            let _footprint_guard = super::footprint::guard(&request.job_id, deadline).await?;
            // The end reading precedes the completion that records the
            // outcome; the writer binds it to that commit.
            let bound =
                super::footprint::before_end(&request.job_id, &request.observer, deadline).await?;
            let job_id = request.job_id.clone();
            let operation = Operation::Complete(request);
            match super::footprint::watched(&client, operation, &job_id, bound, deadline).await? {
                (Value::Complete(value), _) => wire(value),
                _ => Err(arc_ipc::ERROR_DB_BUSY),
            }
        }
        LifecycleRequest::Request(request) => {
            // Metadata only: ownership is checked against the stored job row.
            match call(&client, Operation::Request(request, now()), deadline).await? {
                Value::Request(value) => wire(value),
                _ => Err(arc_ipc::ERROR_DB_BUSY),
            }
        }
        LifecycleRequest::Status(StatusRequest::Recent {}) => {
            match call(&client, Operation::Recent, deadline).await? {
                Value::Status(value) => wire(value),
                _ => Err(arc_ipc::ERROR_DB_BUSY),
            }
        }
        LifecycleRequest::Status(StatusRequest::ById { job_id }) => {
            // Bounded optimistic reconciliation. A concurrent writer may win;
            // reread/reprobe instead of applying stale native evidence.
            for _ in 0..3 {
                let job = match call(&client, Operation::Get(job_id.clone()), deadline).await? {
                    Value::Get(value) => value.map_err(JobError::code)?,
                    _ => return Err(arc_ipc::ERROR_DB_BUSY),
                };
                let Some(job) = job else {
                    return wire(Ok(StatusResult::NotFound {}));
                };
                if job.outcome.is_some() {
                    return wire(Ok(StatusResult::Found { job: Box::new(job) }));
                }
                let ownership = job.child.as_ref().is_some_and(|child| {
                    crate::connection::job_ownership::managed_child(child, &job.observer)
                });
                let evidence = jobs::observe(&job, now().max(job.updated_at_ms))
                    .with_child_ownership(ownership);
                let result = match call(&client, Operation::Reconcile(evidence), deadline).await? {
                    Value::Reconcile(value) => value.map_err(JobError::code)?,
                    _ => return Err(arc_ipc::ERROR_DB_BUSY),
                };
                match result {
                    ReconcileResult::Applied(job) | ReconcileResult::Unchanged(job) => {
                        return wire(Ok(StatusResult::Found { job }))
                    }
                    ReconcileResult::NotFound => return wire(Ok(StatusResult::NotFound {})),
                    ReconcileResult::Stale => (),
                }
            }
            Err(arc_ipc::ERROR_DB_BUSY)
        }
    }
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
