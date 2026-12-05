use super::{
    call, jobs, recover, traffic, DbClient, JobError, JobId, LifecycleRequest, LifecycleStatus,
    ObservationStatus, ObservationTarget, Operation, Phase, StatusRequest, TrafficStatus, Value,
};
use std::time::Instant;

/// Status must observe a child before describing it as running. Use the legacy
/// by-ID reconciliation, which applies verified observations transactionally,
/// then read the Traffic state after any recovery has released its permit.
pub(super) async fn status(
    client: &DbClient,
    id: &JobId,
    extended: bool,
    deadline: Instant,
) -> Result<serde_json::Value, &'static str> {
    recover(client, deadline).await?;
    // Legacy lifecycle records have no Traffic row. Avoid a fresh lifecycle
    // observation for them: the caller can use the protocol-1 result directly.
    match call(client, Operation::Status(id.clone()), deadline).await? {
        Value::Status(value) if matches!(value.as_ref(), Ok(TrafficStatus::NotFound {})) => {
            return serde_json::to_value(TrafficStatus::NotFound {})
                .map_err(|_| arc_ipc::ERROR_DB_BUSY);
        }
        Value::Status(Err(error)) => return Err(error.code()),
        Value::Status(Ok(_)) => (),
        _ => return Err(arc_ipc::ERROR_DB_BUSY),
    }
    let lifecycle = jobs::handle(
        client.clone(),
        LifecycleRequest::Status(StatusRequest::ById { job_id: id.clone() }),
        deadline,
    )
    .await?;
    let lifecycle: LifecycleStatus =
        serde_json::from_value(lifecycle).map_err(|_| arc_ipc::ERROR_DB_BUSY)?;
    if let LifecycleStatus::Found { ref job } = lifecycle {
        // This checks the requested row, not only the FIFO head. The storage
        // transaction rechecks its state and revision before changing it.
        let observation = traffic::QueueObservation::gather(job, jobs::now());
        match call(client, Operation::ReconcileQueue(observation), deadline).await? {
            Value::Reply(value) => {
                value.map_err(JobError::code)?;
            }
            _ => return Err(arc_ipc::ERROR_DB_BUSY),
        }
    }
    let verified_running = matches!(lifecycle,
        LifecycleStatus::Found { ref job }
            if job.phase == Phase::Running
                && job.child.is_some()
                && job.observation.target == ObservationTarget::Child
                && job.observation.status == ObservationStatus::VerifiedMatch
    );
    let state = match call(client, Operation::Status(id.clone()), deadline).await? {
        Value::Status(value) => value.map_err(JobError::code)?,
        _ => return Err(arc_ipc::ERROR_DB_BUSY),
    };
    let state = match state {
        TrafficStatus::Reserved {
            queued_at_ms,
            granted_at_ms,
            ..
        } if verified_running => TrafficStatus::Running {
            queue_wait_ms: granted_at_ms
                .checked_sub(queued_at_ms)
                .ok_or(arc_ipc::ERROR_DB_BUSY)?,
        },
        TrafficStatus::Reserved { .. } if extended => TrafficStatus::Unconfirmed {},
        // If no current identity confirms a recorded running child, let the
        // caller fall back to the reconciled lifecycle's unknown status.
        TrafficStatus::Running { .. } if !verified_running => return Err(arc_ipc::ERROR_DB_BUSY),
        state => state,
    };
    serde_json::to_value(state).map_err(|_| arc_ipc::ERROR_DB_BUSY)
}
