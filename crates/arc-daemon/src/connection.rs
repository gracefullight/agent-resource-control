//! Sequential request handling; database policy is supplied by the worker adapter.

use crate::{
    admission::Requests,
    limits::RuntimeLimits,
    runtime_metrics::{Counter, Gauge, RuntimeMetrics},
    transport,
};
use arc_ipc::{
    DoctorReport, FrameError, Request, Response, ERROR_FRAME_TOO_LARGE, ERROR_INTEGRITY_FAILED,
    ERROR_INVALID_REQUEST, OPERATION_DOCTOR, PROTOCOL_VERSION,
};
use std::{future::Future, sync::Arc};
use tokio::{
    net::UnixStream,
    time::{timeout_at, Instant},
};

#[path = "connection/legacy_projection.rs"]
mod legacy_projection;
use legacy_projection::project_legacy_snapshot;

/// Shared bounded single-writer callback; no IPC caller chooses audit rows.
pub(crate) mod audit_handler {
    use arc_storage::audit::Event;
    use std::{future::Future, pin::Pin, sync::Arc, time::Instant};

    pub(crate) type Handler = Arc<
        dyn Fn(Event, Instant) -> Pin<Box<dyn Future<Output = Result<(), &'static str>> + Send>>
            + Send
            + Sync,
    >;
}
#[path = "connection/audit_job.rs"]
mod audit_job;
#[path = "connection/audit_lifecycle.rs"]
mod audit_lifecycle;
#[path = "connection/classification.rs"]
mod classification;
#[path = "connection/coalescing.rs"]
mod coalescing;
use classification::classify_request;

#[path = "connection/workspace_cache.rs"]
mod workspace_cache;
#[path = "connection/workspace_compound.rs"]
mod workspace_compound;

#[path = "connection/response.rs"]
mod response;
#[path = "connection/stalled.rs"]
mod stalled;
use response::{is_timeout, respond};

#[path = "job_ownership.rs"]
pub(crate) mod job_ownership;
#[path = "connection/reaper_dispatch.rs"]
pub(crate) mod reaper_dispatch;

pub(crate) use arc_ipc::ERROR_DB_BUSY;
#[path = "governor_dispatch.rs"]
pub(crate) mod governor_dispatch;
#[path = "install_record_dispatch.rs"]
pub(crate) mod install_record_dispatch;
#[path = "install_release_dispatch.rs"]
pub(crate) mod install_release_dispatch;
#[path = "operations_capability.rs"]
pub(crate) mod operations_capability;
#[path = "package_update_dispatch.rs"]
pub(crate) mod package_update_dispatch;
#[path = "plugins_dispatch.rs"]
pub(crate) mod plugins_dispatch;
#[path = "plugins_switch_dispatch.rs"]
pub(crate) mod plugins_switch_dispatch;
#[path = "policy_dispatch.rs"]
pub(crate) mod policy_dispatch;
#[path = "sweep_dispatch.rs"]
pub(crate) mod sweep_dispatch;

#[cfg(test)]
#[path = "meter_dispatch_tests.rs"]
mod meter_tests;

/// A worker adapter maps typed DbError values without exposing SQLite to I/O.
pub(crate) enum DoctorOutcome {
    Ready(DoctorReport),
    Busy,
    IntegrityFailed,
}

#[path = "policy_connection.rs"]
mod policy_connection;
#[cfg(test)]
#[allow(unused_imports)] // Individual test targets use different adapters.
pub(crate) use policy_connection::{
    handle_connection, handle_with_job_meter, handle_with_jobs, handle_with_meter,
    handle_with_traffic,
};
#[allow(unused_imports)] // Each target uses the adapter its supervisor needs.
pub(crate) use policy_connection::{handle_with_audit, handle_with_policy, handle_with_reaper};

struct TrafficHandler<T> {
    enabled: bool,
    handle: T,
    meter: Option<arc_meter::SnapshotReader>,
    meter_jobs: Option<crate::job_meter_dispatch::Handler>,
    policy: Option<policy_dispatch::Handler>,
    reaper: Option<reaper_dispatch::Handler>,
    audit: Option<audit_handler::Handler>,
}

async fn handle_inner<D, F, J, G, T, H>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
    jobs: J,
    traffic: TrafficHandler<T>,
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
    J: Fn(arc_ipc::jobs::LifecycleRequest, std::time::Instant) -> G,
    G: Future<Output = Result<serde_json::Value, &'static str>>,
    T: Fn(arc_ipc::traffic::JobRequest, u32, std::time::Instant) -> H,
    H: Future<Output = Result<serde_json::Value, &'static str>>,
{
    // Declared once per connection by `client.identity.v1`; `None` is undeclared.
    let mut role = None;
    loop {
        let start = Instant::now();
        let (declared, _relay) =
            match transport::read_header_with_peer(&stream, start + limits.header_timeout).await {
                Ok(header) => header,
                Err(error @ (FrameError::EmptyFrame | FrameError::TooLarge { .. })) => {
                    let Some(_admission) = requests.try_admit() else {
                        return;
                    };
                    let code = if matches!(error, FrameError::TooLarge { .. }) {
                        ERROR_FRAME_TOO_LARGE
                    } else {
                        ERROR_INVALID_REQUEST
                    };
                    let response = Response::error("", code);
                    respond(&stream, &response, &limits, &metrics, false).await;
                    return;
                }
                Err(error) => {
                    if is_timeout(&error) {
                        metrics.increment(Counter::HeaderTimeouts);
                    }
                    return;
                }
            };
        let Some(_admission) = requests.try_admit() else {
            return;
        };
        let body_guard = metrics.enter(Gauge::RequestBodyBytes, declared as usize);
        let body = match transport::read_body(&stream, declared, start + limits.frame_timeout).await
        {
            Ok(body) => body,
            Err(error) => {
                if is_timeout(&error) {
                    metrics.increment(Counter::FrameTimeouts);
                }
                return;
            }
        };
        let decoded = Request::decode(&body);
        drop(body);
        drop(body_guard);
        let mut request = match decoded {
            Ok(request) => request,
            Err(_) => {
                if !respond(
                    &stream,
                    &Response::error("", ERROR_INVALID_REQUEST),
                    &limits,
                    &metrics,
                    false,
                )
                .await
                {
                    return;
                }
                continue;
            }
        };
        match operations_capability::gate(
            &stream,
            &request,
            &mut role,
            &limits,
            traffic.policy.as_ref(),
            traffic.audit.as_ref(),
            &metrics,
        )
        .await
        {
            Some(true) => continue,
            Some(false) => return,
            None => {}
        }
        if install_release_dispatch::dispatch(
            &stream,
            &request,
            &limits,
            traffic.meter.as_ref(),
            &metrics,
        )
        .await
            || sweep_dispatch::dispatch(
                &stream,
                &request,
                role,
                &limits,
                traffic.policy.as_ref(),
                &metrics,
            )
            .await
            || plugins_switch_dispatch::dispatch(
                &stream,
                &request,
                &limits,
                traffic.policy.as_ref(),
                &metrics,
            )
            .await
            || plugins_dispatch::dispatch(
                &stream,
                &request,
                &limits,
                traffic.policy.as_ref(),
                &metrics,
            )
            .await
            || audit_lifecycle::dispatch(
                &stream,
                &request,
                &limits,
                traffic.audit.as_ref(),
                &metrics,
            )
            .await
            || policy_dispatch::dispatch(
                &stream,
                &request,
                &limits,
                traffic.policy.as_ref(),
                &metrics,
            )
            .await
            || reaper_dispatch::dispatch(&stream, &request, &limits, &traffic.reaper, &metrics)
                .await
        {
            continue;
        }
        // Classification consumes the payload synchronously under request admission.
        // Version rejection in dispatch precedes all typed payload decoding.
        let classified = workspace_cache::handle(&request)
            .or_else(|| workspace_compound::handle(&request))
            .or_else(|| classify_request(&request, arc_ipc::locality::now_ms().unwrap_or(0)));
        classification::observe(
            &request.operation,
            classified.as_ref(),
            |operation, fields| {
                audit_job::classified(
                    traffic.audit.as_ref(),
                    operation,
                    fields,
                    std::time::Instant::now() + limits.db_response_timeout,
                )
            },
        )
        .await;
        let lifecycle = if request.protocol_version == PROTOCOL_VERSION {
            arc_ipc::jobs::LifecycleRequest::decode(&request.operation, &request.payload)
        } else {
            None
        };
        let traffic_probe = traffic.enabled
            && request.protocol_version == PROTOCOL_VERSION
            && matches!(
                request.operation.as_str(),
                arc_ipc::traffic::OPERATION_TRAFFIC_CAPABILITIES
                    | arc_ipc::traffic::OPERATION_BUN_CAPABILITIES
            );
        let probe_valid = traffic_probe && arc_ipc::traffic::decode_probe(&request.payload).is_ok();
        let traffic_job = if traffic.enabled
            && request.protocol_version == PROTOCOL_VERSION
            && matches!(
                request.operation.as_str(),
                arc_ipc::traffic::OPERATION_TRAFFIC_JOB | arc_ipc::traffic::OPERATION_BUN_JOB
            ) {
            Some(arc_ipc::traffic::decode_job_for(
                &request.operation,
                &request.payload,
            ))
        } else {
            None
        };
        // Meter payloads are resolved here; a validated lifecycle payload may
        // remain until its observer has confirmed the complete relayed request.
        let latest_event = if request.protocol_version == PROTOCOL_VERSION
            && request.operation == arc_ipc::coalescing::OPERATION
        {
            Some(coalescing::response(&request, traffic.meter.as_ref()))
        } else {
            None
        };
        let metered = if request.protocol_version == PROTOCOL_VERSION
            && request.operation == arc_ipc::meter::OPERATION_METER_SNAPSHOT
        {
            Some(crate::meter::response(&request, traffic.meter.as_ref()))
        } else {
            None
        };
        let job_meter =
            if traffic.meter_jobs.is_some() && request.protocol_version == PROTOCOL_VERSION {
                arc_ipc::meter::JobMeterRequest::decode(&request.operation, &request.payload)
            } else {
                None
            };
        let request_bound_to_observer = match &lifecycle {
            Some(Ok(input)) => match job_ownership::observer(input) {
                Some(observer) if crate::platform::peer_pid(&stream).ok() != Some(observer.pid) => {
                    job_ownership::confirm_request(&request, observer, start + limits.frame_timeout)
                        .await
                }
                _ => false,
            },
            _ => false,
        };
        request.payload = serde_json::Value::Null;
        let response = if let Some(input) = job_meter {
            crate::job_meter_dispatch::response(
                traffic.meter_jobs.as_ref().expect("enabled Meter"),
                &stream,
                &request.request_id,
                input,
                &limits,
                &metrics,
            )
            .await
        } else if let Some(response) = latest_event.or(metered) {
            response
        } else if traffic_probe {
            if probe_valid {
                Response::ok(
                    &request.request_id,
                    serde_json::to_value(
                        if request.operation == arc_ipc::traffic::OPERATION_BUN_CAPABILITIES {
                            arc_ipc::traffic::Capabilities::bun_supported()
                        } else {
                            arc_ipc::traffic::Capabilities::supported()
                        },
                    )
                    .expect("serializable capability"),
                )
            } else {
                Response::error(&request.request_id, ERROR_INVALID_REQUEST)
            }
        } else if let Some(input) = traffic_job {
            match (input, crate::platform::peer_pid(&stream)) {
                (Err(code), _) => Response::error(&request.request_id, code),
                (_, Err(_)) => Response::error(&request.request_id, ERROR_INVALID_REQUEST),
                (Ok(input), Ok(peer)) => {
                    #[cfg(test)]
                    let bun_enqueue = request.operation == arc_ipc::traffic::OPERATION_BUN_JOB
                        && matches!(&input, arc_ipc::traffic::JobRequest::Enqueue { .. });
                    let deadline = std::time::Instant::now() + limits.db_response_timeout;
                    match timeout_at(
                        Instant::from_std(deadline),
                        (traffic.handle)(input, peer, deadline),
                    )
                    .await
                    {
                        Ok(Ok(value)) => {
                            #[cfg(test)]
                            if bun_enqueue
                                && value.get("state").and_then(serde_json::Value::as_str)
                                    == Some("GRANTED")
                                && drop_bun_grant_for_test(peer)
                            {
                                return;
                            }
                            Response::ok(&request.request_id, value)
                        }
                        Ok(Err(code)) => Response::error(
                            &request.request_id,
                            if request.operation == arc_ipc::traffic::OPERATION_BUN_JOB
                                && code == arc_ipc::ERROR_UNSUPPORTED_CAPABILITY
                            {
                                ERROR_INVALID_REQUEST
                            } else {
                                code
                            },
                        ),
                        Err(_) => {
                            metrics.increment(Counter::DbTimeouts);
                            Response::error(&request.request_id, ERROR_DB_BUSY)
                        }
                    }
                }
            }
        } else if let Some(input) = lifecycle {
            match input {
                Err(code) => Response::error(&request.request_id, code),
                Ok(input)
                    if job_ownership::authorize(&input, &stream, request_bound_to_observer)
                        .is_err() =>
                {
                    audit_job::denied(
                        traffic.audit.as_ref(),
                        &request.operation,
                        crate::platform::peer_pid(&stream).ok(),
                        std::time::Instant::now() + limits.db_response_timeout,
                    )
                    .await;
                    Response::error(&request.request_id, ERROR_INVALID_REQUEST)
                }
                Ok(input) => {
                    let deadline = std::time::Instant::now() + limits.db_response_timeout;
                    match timeout_at(Instant::from_std(deadline), jobs(input, deadline)).await {
                        Ok(Ok(mut value)) => {
                            if !arc_ipc::jobs::carries_locality_vocabulary(&request.operation) {
                                project_legacy_snapshot(&mut value);
                            }
                            Response::ok(&request.request_id, value)
                        }
                        Ok(Err(code)) => Response::error(&request.request_id, code),
                        Err(_) => {
                            metrics.increment(Counter::DbTimeouts);
                            Response::error(&request.request_id, ERROR_DB_BUSY)
                        }
                    }
                }
            }
        } else if let Some(response) = classified {
            response
        } else if request.protocol_version == PROTOCOL_VERSION
            && request.operation == OPERATION_DOCTOR
        {
            let deadline = std::time::Instant::now() + limits.db_response_timeout;
            match timeout_at(Instant::from_std(deadline), doctor(deadline)).await {
                Ok(DoctorOutcome::Ready(report)) => arc_ipc::dispatch_with_sweeper(
                    &request,
                    || Ok(report),
                    sweep_dispatch::health(),
                ),
                Ok(DoctorOutcome::IntegrityFailed) => {
                    Response::error(&request.request_id, ERROR_INTEGRITY_FAILED)
                }
                outcome => {
                    if outcome.is_err() {
                        metrics.increment(Counter::DbTimeouts);
                    }
                    Response::error(&request.request_id, ERROR_DB_BUSY)
                }
            }
        } else {
            arc_ipc::dispatch_with_sweeper(
                &request,
                || unreachable!("non-doctor dispatch cannot use the database"),
                sweep_dispatch::health(),
            )
        };
        let negotiated = arc_ipc::compute_location::negotiated(&request.operation);
        if !respond(&stream, &response, &limits, &metrics, negotiated).await {
            return;
        }
    }
}

// Only the test daemon subprocess enables this fault. Stop its authenticated
// CLI after the worker committed and close the connection without the reply.
#[cfg(test)]
fn drop_bun_grant_for_test(peer: u32) -> bool {
    let Some(marker) = std::env::var_os("ARC_TEST_BUN_GRANT_ACK_LOST") else {
        return false;
    };
    assert_eq!(unsafe { libc::kill(peer as i32, libc::SIGSTOP) }, 0);
    std::fs::write(marker, b"GRANTED").expect("write committed-grant test marker");
    true
}
