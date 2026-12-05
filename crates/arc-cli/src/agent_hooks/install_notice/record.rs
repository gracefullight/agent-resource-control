//! Lane C: send one install trust review to the daemon as
//! `plugins.install.v1.record` (R-016 item 2; contract D6). Only the daemon
//! holding the `plugins.install.v1` advertisement, which must also be the
//! authenticated peer, is sent the record; its single writer stores it in
//! `adapter_installations`. A daemon that is unreachable or does not hold
//! the capability does not stop an install that passed review; the notice
//! then says the review was not recorded. A refused review is recorded
//! best-effort and nothing else is written.
use arc_ipc::{
    client::{advertisement, Continuity, Failure, Session},
    plugins::install_record::{self as wire, InstallRecord, RecordResult},
    Request,
};
use std::time::{Duration, Instant};

/// One record exchange, connect included, never takes longer than this.
const BUDGET: Duration = Duration::from_secs(3);

/// Why a review was not recorded.
#[derive(Debug, PartialEq, Eq)]
enum NotRecorded {
    Unreachable,
    Unsupported,
    Failed(Failure),
}

/// Send `record` and print one line saying whether it was stored.
pub(crate) fn record(record: &InstallRecord) {
    match send(record) {
        Ok(()) => eprintln!("Trust review recorded by the ARC daemon."),
        Err(NotRecorded::Unreachable) => {
            eprintln!("Trust review not recorded: daemon unreachable.")
        }
        Err(NotRecorded::Unsupported) => eprintln!(
            "Trust review not recorded: the running daemon does not offer {}.",
            wire::CAPABILITY
        ),
        Err(NotRecorded::Failed(failure)) => {
            eprintln!("Trust review not recorded: the daemon did not store it ({failure:?}).")
        }
    }
}

fn send(record: &InstallRecord) -> Result<(), NotRecorded> {
    let socket = arc_core::socket_path().map_err(|_| NotRecorded::Unreachable)?;
    let holder = advertisement::holder(&socket, wire::ADVERTISEMENT);
    let deadline = Instant::now() + BUDGET;
    let continuity = Continuity::default();
    let mut session = Session::connect_until(&socket, deadline, &|| false, Some(&continuity))
        .map_err(|_| NotRecorded::Unreachable)?;
    // Connecting sends nothing; it only tells "no daemon" from "older daemon".
    match (holder, continuity.identity()) {
        (Some(holder), Some(peer)) if peer.pid == holder => {}
        _ => return Err(NotRecorded::Unsupported),
    }
    let mut request = Request::new(
        format!("arcctl-install-record-{}", std::process::id()),
        wire::OPERATION_RECORD,
    );
    request.payload = serde_json::to_value(record).map_err(|_| NotRecorded::Unsupported)?;
    let value = session
        .exchange(&request, &|| false)
        .map_err(|failure| match failure {
            Failure::Unsupported | Failure::Protocol => NotRecorded::Unsupported,
            failure => NotRecorded::Failed(failure),
        })?;
    match serde_json::from_value::<RecordResult>(value) {
        Ok(RecordResult { recorded: true }) => Ok(()),
        _ => Err(NotRecorded::Failed(Failure::InvalidReply)),
    }
}
