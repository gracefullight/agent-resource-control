//! Lane C: `plugins.install.v1.record` (R-016 item 2; SRS §14.4 L1996).
//!
//! One record per `arcctl hooks install` trust review, stored by the single
//! SQLite writer in `adapter_installations` (migration 0013) as
//! `policy_dispatch::Input::InstallRecord`. The record is decoded and
//! validated here before it reaches the writer; the reply is
//! `{"recorded": true}` once the row committed.
use super::policy_dispatch::{Handler, Input, Value};
use crate::limits::RuntimeLimits;
use arc_ipc::{
    plugins::install_record::{self as wire, InstallRecord, RecordResult},
    Request, Response, PROTOCOL_VERSION,
};
use arc_storage::jobs::JobError;
use rusqlite::Connection;
use std::time::Instant;
use tokio::net::UnixStream;

/// The reply to one record request.
pub(crate) async fn response(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    handler: Option<&Handler>,
) -> Response {
    if request.protocol_version != PROTOCOL_VERSION {
        return super::operations_capability::unsupported(request);
    }
    let Some(handler) = handler else {
        return Response::error(&request.request_id, arc_ipc::ERROR_UNSUPPORTED_CAPABILITY);
    };
    let record = match wire::decode_record(&request.payload) {
        Ok(record) => record,
        Err(code) => return Response::error(&request.request_id, code),
    };
    let Ok(peer) = crate::platform::peer_pid(stream) else {
        return Response::error(&request.request_id, arc_ipc::ERROR_INVALID_REQUEST);
    };
    let end = Instant::now() + limits.db_response_timeout;
    // Reserve response time within the same absolute budget.
    let work_end = end
        - limits
            .write_timeout
            .min(end.saturating_duration_since(Instant::now()) / 2);
    let result = tokio::time::timeout_at(
        tokio::time::Instant::from_std(work_end),
        handler(Input::InstallRecord(record), peer, work_end),
    )
    .await
    .unwrap_or(Err(arc_ipc::ERROR_DB_BUSY));
    match result {
        Ok(Value::Read(value)) => Response::ok(&request.request_id, value),
        Ok(_) => Response::error(&request.request_id, arc_ipc::ERROR_DB_BUSY),
        Err(code) => Response::error(&request.request_id, code),
    }
}

/// Store one record on the single writer, at `now_ms`.
pub(crate) fn execute(
    connection: &mut Connection,
    record: InstallRecord,
    now_ms: u64,
) -> Result<Value, JobError> {
    arc_storage::adapter_installation::record(connection, &record, now_ms)?;
    Ok(Value::Read(serde_json::json!(RecordResult {
        recorded: true
    })))
}
