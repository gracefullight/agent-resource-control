//! Phase 4 closeout (MET-029 item 1, G-04 item 1): the proxy probe's
//! `meter.responsiveness.record` batch write and the `meter.responsiveness`
//! typed read (`arc_ipc::meter::responsiveness`), advertised by
//! `.meter-responsiveness-v1` (`capability_advertisement.rs`).
//!
//! Called from `policy_dispatch::dispatch` on the authenticated connection;
//! each request runs on the single SQLite writer as `Input::Responsiveness`
//! through `db_worker::policy`. [`execute`] stores one arm's batch (its
//! sample rows and exactly one `meter.responsiveness.arm` audit row, in one
//! IMMEDIATE transaction; never `policy.changed`) and answers the stored
//! sample count, P50 and P95 (`arc_storage::responsiveness`).
use super::{write, Handler, Input, RuntimeLimits, Value};
use crate::runtime_metrics::RuntimeMetrics;
use arc_ipc::{meter::responsiveness as wire, Request, Response, PROTOCOL_VERSION};
use arc_storage::jobs::JobError as E;
use std::{sync::Arc, time::Instant};
use tokio::net::UnixStream;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Query {
    Record(wire::RecordBatch),
    Read(wire::ResponsivenessQuery),
}

fn classify(request: &Request) -> Option<Result<Query, &'static str>> {
    if request.protocol_version != PROTOCOL_VERSION {
        return None;
    }
    Some(match request.operation.as_str() {
        wire::OPERATION_RECORD => wire::decode_record(&request.payload).map(Query::Record),
        wire::OPERATION_READ => wire::decode_query(&request.payload).map(Query::Read),
        _ => return None,
    })
}

pub(super) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    handler: Option<&Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    let Some(query) = classify(request) else {
        return false;
    };
    let deadline = Instant::now() + limits.db_response_timeout;
    let error = |code| Response::error(&request.request_id, code);
    let Some(handler) = handler else {
        let response = error(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY);
        write(stream, &response, deadline, metrics).await;
        return true;
    };
    let work_end = deadline
        - limits
            .write_timeout
            .min(deadline.saturating_duration_since(Instant::now()) / 2);
    let response = match (query, crate::platform::peer_pid(stream)) {
        (Err(code), _) => error(code),
        (_, Err(_)) => error(arc_ipc::ERROR_INVALID_REQUEST),
        (Ok(query), Ok(peer)) => match tokio::time::timeout_at(
            tokio::time::Instant::from_std(work_end),
            handler(Input::Responsiveness(query), peer, work_end),
        )
        .await
        .unwrap_or(Err(arc_ipc::ERROR_DB_BUSY))
        {
            Ok(Value::Read(value)) => Response::ok(&request.request_id, value),
            Err(code) => error(code),
            Ok(_) => error(arc_ipc::ERROR_DB_BUSY),
        },
    };
    write(stream, &response, deadline, metrics).await;
    true
}

/// Run one request on the single writer; the reply value is sent unchanged.
pub(crate) fn execute(
    connection: &mut rusqlite::Connection,
    query: Query,
    now_ms: u64,
) -> Result<serde_json::Value, E> {
    let reply = match query {
        Query::Record(batch) => {
            let recorded = arc_storage::responsiveness::record(connection, &batch, now_ms)?;
            serde_json::to_value(wire::RecordResult {
                schema_version: wire::SCHEMA_VERSION,
                run_id: batch.run_id,
                arm: batch.arm,
                recorded,
            })
        }
        Query::Read(query) => {
            let stored = arc_storage::responsiveness::summary(
                connection,
                &query.run_id,
                query.arm.as_str(),
            )?;
            serde_json::to_value(wire::ResponsivenessSummary {
                schema_version: wire::SCHEMA_VERSION,
                metric: wire::METRIC.to_owned(),
                run_id: query.run_id,
                arm: query.arm,
                sample_count: stored.sample_count,
                p50_ms: stored.p50_ms,
                p95_ms: stored.p95_ms,
            })
        }
    };
    reply.map_err(|_| E::StorageFailure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request(operation: &str, payload: serde_json::Value) -> Request {
        let mut request = Request::new("responsiveness", operation);
        request.payload = payload;
        request
    }

    #[test]
    fn only_the_responsiveness_operations_are_routed_here() {
        let read = request(wire::OPERATION_READ, json!({"run_id": "r-1", "arm": "off"}));
        assert!(matches!(classify(&read), Some(Ok(Query::Read(_)))));
        let bad = request(wire::OPERATION_RECORD, json!({"run_id": "r-1"}));
        assert_eq!(classify(&bad), Some(Err(arc_ipc::ERROR_INVALID_REQUEST)));
        assert_eq!(classify(&request("meter.snapshot", json!({}))), None);
    }

    #[test]
    fn a_recorded_arm_is_read_back_with_its_count_and_percentiles() {
        let dir = std::env::temp_dir().join(format!(
            "arc-responsiveness-dispatch-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut connection = arc_storage::open_and_migrate(dir.join("arc.db")).unwrap();
        let samples: Vec<_> = (0..3u32)
            .map(|i| {
                json!({"index": i, "requested_at_ms": 10, "completed_at_ms": 11,
                            "latency_ms": f64::from(i) + 0.5})
            })
            .collect();
        let batch = json!({"run_id": "r-1", "arm": "on", "samples": samples,
            "summary": {"runs": 1, "completed": 1, "exit_codes": [0], "wall_ms": 5,
                        "cpu_core_seconds": 0.01, "peak_rss_bytes": null}});
        let record = request(wire::OPERATION_RECORD, batch);
        let Some(Ok(query)) = classify(&record) else {
            panic!("record not routed")
        };
        let reply = execute(&mut connection, query.clone(), 1_000).unwrap();
        assert_eq!(
            reply,
            json!({"schema_version": 1, "run_id": "r-1", "arm": "on", "recorded": 3})
        );
        assert_eq!(execute(&mut connection, query, 1_001), Err(E::Conflict));
        let read = request(wire::OPERATION_READ, json!({"run_id": "r-1", "arm": "on"}));
        let Some(Ok(query)) = classify(&read) else {
            panic!("read not routed")
        };
        let summary = execute(&mut connection, query, 1_002).unwrap();
        assert_eq!(
            summary,
            json!({"schema_version": 1, "metric": wire::METRIC, "run_id": "r-1", "arm": "on",
                   "sample_count": 3, "p50_ms": 1.5, "p95_ms": 2.5})
        );
        drop(connection);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
