//! Phase 3 `sweep.*` and `telemetry.status` operations (contract, wave 1).
//!
//! Routed before the policy dispatcher, on the existing owner-authenticated
//! handler (`crate::sweep::handle`). A connection that declared a narrowed
//! (adapter or hook-exec) role may read but may not register, remove, pause
//! or resume a root or start a pass: those requests are refused with
//! `UNTRUSTED_ADAPTER` before any decoding work reaches the writer.
use super::policy_dispatch::{self, Handler};
use crate::{limits::RuntimeLimits, runtime_metrics::RuntimeMetrics};
use arc_ipc::{
    client::identity::{ClientRole, ERROR_UNTRUSTED_ADAPTER},
    governor::GovernorSwitchKey as Key,
    sweep::{
        self as wire,
        birth::{self, BirthReport},
        inventory::{self, InventoryRequest, ScanRequest},
        project::{self, RootsRequest},
        HistoryRequest, RunRequest, SweeperHealth,
    },
    Request, Response, PROTOCOL_VERSION,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::net::UnixStream;

/// A decoded request, answered by `crate::sweep::handle`.
pub(crate) enum Input {
    Capabilities,
    Roots(RootsRequest),
    Run(RunRequest),
    History(HistoryRequest),
    DockerStatus,
    TelemetryStatus,
    Scan(ScanRequest),
    Inventory(InventoryRequest),
    Metrics,
    /// `sweep.birth` (owned-resources contract), verified against the peer.
    Birth(Box<BirthReport>),
}

/// The health inputs; defaults match a fresh database with no Docker.
struct Health {
    governor: AtomicBool,
    enabled: AtomicBool,
    scan_only: AtomicBool,
    project_roots: AtomicBool,
    docker_switch: AtomicBool,
    docker_available: AtomicBool,
}
static HEALTH: Health = Health {
    governor: AtomicBool::new(true),
    enabled: AtomicBool::new(true),
    scan_only: AtomicBool::new(false),
    project_roots: AtomicBool::new(false),
    docker_switch: AtomicBool::new(true),
    docker_available: AtomicBool::new(false),
};

/// The derived `sweeper` health of this daemon.
pub(crate) fn health() -> SweeperHealth {
    let read = |flag: &AtomicBool| flag.load(Ordering::Acquire);
    SweeperHealth::derive(
        read(&HEALTH.governor),
        read(&HEALTH.enabled),
        read(&HEALTH.scan_only),
        read(&HEALTH.project_roots),
        read(&HEALTH.docker_switch) && read(&HEALTH.docker_available),
    )
}

/// The switch inputs of the health, read on `connection`; `None` when any
/// read fails.
pub(crate) fn switch_inputs(connection: &rusqlite::Connection) -> Option<[bool; 5]> {
    use arc_storage::sweep_switch::enabled;
    Some([
        arc_storage::governor::get_switch(connection).ok()?.enabled,
        enabled(connection, Key::SweeperEnabled).ok()?,
        enabled(connection, Key::SweeperScanOnly).ok()?,
        enabled(connection, Key::SweeperProjectRoots).ok()?,
        enabled(connection, Key::SweeperDocker).ok()?,
    ])
}

/// Re-read the switches after a committed change. A failed read keeps the
/// last known inputs.
pub(crate) fn refresh_health(connection: &rusqlite::Connection) {
    let Some(values) = switch_inputs(connection) else {
        return;
    };
    let flags = [
        &HEALTH.governor,
        &HEALTH.enabled,
        &HEALTH.scan_only,
        &HEALTH.project_roots,
        &HEALTH.docker_switch,
    ];
    for (flag, value) in flags.into_iter().zip(values) {
        flag.store(value, Ordering::Release);
    }
}

/// Lane B reports whether the configured local engine passed its check.
pub(crate) fn set_docker_available(available: bool) {
    HEALTH.docker_available.store(available, Ordering::Release);
}

/// A pass may walk roots or call Docker; reads use the normal budget.
const RUN_BUDGET: Duration = Duration::from_secs(300);

fn decode(request: &Request) -> Result<Input, &'static str> {
    let payload = &request.payload;
    match request.operation.as_str() {
        wire::OPERATION_CAPABILITIES => wire::decode_empty(payload).map(|_| Input::Capabilities),
        wire::OPERATION_ROOTS => project::decode_roots(payload).map(Input::Roots),
        wire::OPERATION_RUN => wire::decode_run(payload).map(Input::Run),
        wire::OPERATION_HISTORY => wire::decode_history(payload).map(Input::History),
        wire::OPERATION_DOCKER_STATUS => wire::decode_empty(payload).map(|_| Input::DockerStatus),
        wire::OPERATION_TELEMETRY_STATUS => {
            wire::decode_empty(payload).map(|_| Input::TelemetryStatus)
        }
        wire::OPERATION_SCAN => inventory::decode_scan(payload).map(Input::Scan),
        wire::OPERATION_INVENTORY => inventory::decode_inventory(payload).map(Input::Inventory),
        wire::OPERATION_METRICS => wire::decode_empty(payload).map(|_| Input::Metrics),
        birth::OPERATION_BIRTH => {
            birth::decode_birth(payload).map(|report| Input::Birth(Box::new(report)))
        }
        _ => Err(arc_ipc::ERROR_INVALID_REQUEST),
    }
}

fn mutation(input: &Input) -> bool {
    match input {
        Input::Roots(request) => request.is_mutation(),
        Input::Run(_) | Input::Scan(_) => true,
        _ => false,
    }
}

/// Return true when the operation was a sweep operation and was answered.
pub(crate) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    role: Option<ClientRole>,
    limits: &RuntimeLimits,
    handler: Option<&Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    if request.protocol_version != PROTOCOL_VERSION || !wire::served(&request.operation) {
        return false;
    }
    let run = matches!(
        request.operation.as_str(),
        wire::OPERATION_RUN | wire::OPERATION_SCAN
    );
    let end = Instant::now()
        + if run {
            RUN_BUDGET
        } else {
            limits.db_response_timeout
        };
    let send = |response: Response| async move {
        policy_dispatch::write(stream, &response, end, metrics).await
    };
    let Some(handler) = handler else {
        send(Response::error(
            &request.request_id,
            arc_ipc::ERROR_UNSUPPORTED_CAPABILITY,
        ))
        .await;
        return true;
    };
    let input = decode(request);
    let is_mutation = input.as_ref().is_ok_and(mutation);
    if is_mutation && role.is_some_and(|role| role.vendor().is_some()) {
        send(Response::error(
            &request.request_id,
            ERROR_UNTRUSTED_ADAPTER,
        ))
        .await;
        return true;
    }
    let work_end = end
        - limits
            .write_timeout
            .min(end.saturating_duration_since(Instant::now()) / 2);
    let result = match (input, crate::platform::peer_pid(stream)) {
        (Err(code), _) => Err(code),
        (_, Err(_)) => Err(arc_ipc::ERROR_INVALID_REQUEST),
        (Ok(input), Ok(peer)) => tokio::time::timeout_at(
            tokio::time::Instant::from_std(work_end),
            handler(policy_dispatch::Input::Sweep(input), peer, work_end),
        )
        .await
        .unwrap_or(Err(arc_ipc::ERROR_DB_BUSY)),
    };
    let response = match result {
        Ok(policy_dispatch::Value::Read(value)) => Response::ok(&request.request_id, value),
        Ok(_) => Response::error(&request.request_id, wire::ERROR_UNAVAILABLE),
        Err(code) if code == arc_ipc::ERROR_DB_BUSY => Response::error(
            &request.request_id,
            if is_mutation {
                wire::ERROR_WRITE_UNCERTAIN
            } else {
                wire::ERROR_UNAVAILABLE
            },
        ),
        Err(code) => Response::error(&request.request_id, code),
    };
    send(response).await;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn input(operation: &str, payload: serde_json::Value) -> Result<Input, &'static str> {
        let mut request = Request::new("r", operation);
        request.payload = payload;
        decode(&request)
    }

    /// A scan is refused to a narrowed role like a run; the reads are not.
    #[test]
    fn scan_is_a_mutation_and_the_headless_reads_are_not() {
        let scan = input(wire::OPERATION_SCAN, json!({"kind": "project"})).unwrap();
        assert!(mutation(&scan));
        let run = input(wire::OPERATION_RUN, json!({"kind": "docker"})).unwrap();
        assert!(mutation(&run));
        for (operation, payload) in [
            (
                wire::OPERATION_INVENTORY,
                json!({"kind": "docker", "limit": 200}),
            ),
            (wire::OPERATION_INVENTORY, serde_json::Value::Null),
            (wire::OPERATION_METRICS, json!({})),
        ] {
            assert!(
                !mutation(&input(operation, payload).unwrap()),
                "{operation}"
            );
        }
        for (operation, payload) in [
            (wire::OPERATION_SCAN, json!({})),
            (
                wire::OPERATION_SCAN,
                json!({"kind": "project", "now": true}),
            ),
            (wire::OPERATION_INVENTORY, json!({"limit": 0})),
            (wire::OPERATION_INVENTORY, json!({"limit": 201})),
            (
                wire::OPERATION_METRICS,
                json!({"name": "gc.process.terminated"}),
            ),
        ] {
            assert!(input(operation, payload).is_err(), "{operation}");
        }
        for operation in wire::OPERATIONS.iter().chain(&wire::HEADLESS_OPERATIONS) {
            assert!(wire::served(operation), "{operation}");
        }
        assert!(!wire::served("sweep.scan_only"));
    }
}
