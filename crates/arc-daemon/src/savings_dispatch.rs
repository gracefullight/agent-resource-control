//! Authenticated savings operations run on the existing single database writer.
use super::{write, Handler, Input, RuntimeLimits, Value};
use crate::runtime_metrics::RuntimeMetrics;
use arc_ipc::{meter::savings as wire, Request, Response, PROTOCOL_VERSION};
use std::{sync::Arc, time::Instant};
use tokio::net::UnixStream;

pub(crate) enum Query {
    Record(Box<wire::ComparisonObservation>),
    Compare(wire::ComparisonRequest),
    Latest,
}

pub(super) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    handler: Option<&Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    if request.protocol_version != PROTOCOL_VERSION {
        return false;
    }
    let query = match request.operation.as_str() {
        wire::OPERATION_RECORD => {
            wire::decode_observation(&request.payload).map(|o| Query::Record(Box::new(o)))
        }
        wire::OPERATION_COMPARE => wire::decode_comparison(&request.payload).map(Query::Compare),
        wire::OPERATION_LATEST => {
            if request.payload.as_object().is_some_and(|o| o.is_empty()) {
                Ok(Query::Latest)
            } else {
                Err(arc_ipc::ERROR_INVALID_REQUEST)
            }
        }
        _ => return false,
    };
    let deadline = Instant::now() + limits.db_response_timeout;
    let error = |code| Response::error(&request.request_id, code);
    let Some(handler) = handler else {
        write(
            stream,
            &error(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY),
            deadline,
            metrics,
        )
        .await;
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
            handler(Input::Savings(query), peer, work_end),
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

pub(crate) fn execute(
    connection: &mut rusqlite::Connection,
    query: Query,
    now_ms: u64,
) -> Result<serde_json::Value, arc_storage::jobs::JobError> {
    use arc_storage::jobs::JobError;
    match query {
        Query::Record(observation) => {
            arc_storage::savings::record(connection, &observation, now_ms)?;
            Ok(serde_json::json!({"id": observation.id}))
        }
        Query::Compare(query) => serde_json::to_value(arc_storage::savings::report(
            connection,
            Some(&query),
            now_ms,
        )?)
        .map_err(|_| JobError::StorageFailure),
        Query::Latest => {
            serde_json::to_value(arc_storage::savings::report(connection, None, now_ms)?)
                .map_err(|_| JobError::StorageFailure)
        }
    }
}
