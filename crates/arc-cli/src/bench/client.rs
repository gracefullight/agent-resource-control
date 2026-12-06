//! The bench's two daemon requests: one `meter.responsiveness.record` batch
//! per arm and the `meter.responsiveness` typed read. Both are gated on the
//! daemon's standing `meter.responsiveness.v1` advertisement; an older
//! daemon (no advertisement, or an Unsupported answer from a daemon replaced
//! since) gets a clear result naming the missing operation. The record is
//! sent once, never retried, so a batch is stored at most once.
use arc_ipc::{
    client::{advertisement, exchange_until, ExchangeOptions, Failure},
    meter::responsiveness::{
        decode_record_result, decode_summary, RecordBatch, RecordResult, ResponsivenessQuery,
        ResponsivenessSummary, ADVERTISEMENT, CAPABILITY, OPERATION_READ, OPERATION_RECORD,
    },
    Request,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub(super) const UNAVAILABLE: &str =
    "DAEMON_UNAVAILABLE\nThe ARC daemon is not reachable. Start the ARC daemon and run this command again.";
const TIMEOUT: Duration = Duration::from_secs(10);

pub(super) fn unsupported(operation: &str) -> String {
    format!(
        "UNSUPPORTED_CAPABILITY\nThis ARC daemon does not support {operation} ({CAPABILITY}). \
         Update and restart the ARC daemon, then run this command again."
    )
}

/// Fail unless the daemon beside `socket` advertises the capability.
pub(super) fn require(socket: &Path, operation: &str) -> Result<(), String> {
    if !socket.exists() {
        return Err(UNAVAILABLE.to_owned());
    }
    advertisement::holder(socket, ADVERTISEMENT)
        .map(|_| ())
        .ok_or_else(|| unsupported(operation))
}

pub(super) fn record(socket: &Path, batch: &RecordBatch) -> Result<RecordResult, String> {
    let payload = serde_json::to_value(batch).map_err(|_| invalid_reply())?;
    let value = exchange(socket, OPERATION_RECORD, payload)?;
    decode_record_result(&value, batch).map_err(|_| invalid_reply())
}

pub(super) fn read(
    socket: &Path,
    query: &ResponsivenessQuery,
) -> Result<ResponsivenessSummary, String> {
    let payload = serde_json::to_value(query).map_err(|_| invalid_reply())?;
    let value = exchange(socket, OPERATION_READ, payload)?;
    decode_summary(&value, query).map_err(|_| invalid_reply())
}

fn exchange(
    socket: &Path,
    operation: &'static str,
    payload: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let mut request = Request::new(crate::request_id(), operation);
    request.payload = payload;
    exchange_until(
        socket,
        &request,
        Instant::now() + TIMEOUT,
        &|| false,
        &mut false,
        ExchangeOptions {
            continuity: None,
            retry_busy: false,
        },
    )
    .map_err(|failure| message(operation, failure))
}

fn invalid_reply() -> String {
    "IPC_ERROR\nThe daemon did not return a valid responsiveness reply. Use matching arcctl and daemon versions.".to_owned()
}

fn message(operation: &str, failure: Failure) -> String {
    match failure {
        Failure::Unsupported => unsupported(operation),
        Failure::Rejected => format!(
            "INVALID_REQUEST\nThe daemon refused {operation}. A run and arm is recorded once; run the bench again for a new run."
        ),
        Failure::Unavailable | Failure::Uncertain | Failure::Busy => format!(
            "METER_UNAVAILABLE\n{operation} did not complete. Check the daemon connection and run the bench again."
        ),
        Failure::Protocol => {
            "PROTOCOL_INCOMPATIBLE\nUse matching arcctl and daemon protocol versions.".to_owned()
        }
        Failure::InvalidEndpoint => {
            "IPC_ERROR\nThe daemon endpoint could not be authenticated.".to_owned()
        }
        _ => invalid_reply(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_daemon_is_told_to_update_and_restart() {
        let text = message(OPERATION_RECORD, Failure::Unsupported);
        assert!(text.starts_with("UNSUPPORTED_CAPABILITY\n"), "{text}");
        assert!(text.contains("meter.responsiveness.record"), "{text}");
        assert!(text.contains("Update and restart the ARC daemon"), "{text}");
        let missing = std::env::temp_dir().join("arc-bench-no-daemon/arc.sock");
        assert_eq!(
            require(&missing, OPERATION_READ),
            Err(UNAVAILABLE.to_owned())
        );
    }
}
