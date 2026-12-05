//! Lane A: the daemon facts the Cursor Guard denies on (contract D2).
//!
//! The command's class is the daemon's own `job.classify` record (the
//! protocol-1 operation every daemon serves). Then three bounded reads,
//! each from the process that holds the operation's advertisement beside
//! the socket and is that connection's authenticated peer: the Cursor
//! switch (`plugins.switch.v1.get`), the Governor switch
//! (`policy.get_switch`) and the Cursor coverage resolution
//! (`plugins.catalogue.v1.list`, HOME scope only). The Guard denies only
//! a governed local class, and only when all three answer, the Cursor
//! switch and the Governor are ON and Cursor resolves to a mode other than
//! Observe. A missing socket, an
//! unadvertised or older daemon, a peer that does not negotiate an
//! operation, a timeout or any invalid reply is `false`: the hook allows
//! (fail-open), as the rewrite does with no daemon.
use arc_ipc::{
    client::{advertisement, Continuity, Session},
    governor::{decode_switch_read_result, GetGovernorSwitchRequest, OPERATION_GET_SWITCH},
    plugins::{self as catalogue, switch, CoverageMode, VendorId},
    Classification, ClassifyRequest, Request, OPERATION_JOB_CLASSIFY,
};
use serde_json::Value;
use std::{
    path::Path,
    time::{Duration, Instant},
};

/// The whole budget of the three reads, connects included. The catalogue
/// read runs the daemon's bounded vendor detection.
const BUDGET: Duration = Duration::from_secs(5);

/// The governed local class of `command` when the Guard must deny it.
pub(super) fn governed_class(command: &str) -> Option<&'static str> {
    let socket = arc_core::socket_path().ok()?;
    let deadline = Instant::now() + BUDGET;
    let holder = advertisement::holder(&socket, switch::ADVERTISEMENT)?;
    let class = classify(&socket, holder, command, deadline)?;
    (cursor_on(&socket, deadline)
        && governor_active(&socket, deadline)
        && cursor_resolution(&socket, deadline).is_some_and(|mode| mode != CoverageMode::Observe))
    .then_some(class)
}

fn classify(socket: &Path, holder: u32, command: &str, deadline: Instant) -> Option<&'static str> {
    let payload = serde_json::to_value(ClassifyRequest {
        command: command.to_owned(),
        shell_kind: "sh".into(),
    })
    .ok()?;
    let value = exchange(socket, holder, OPERATION_JOB_CLASSIFY, payload, deadline)?;
    let result: Classification = serde_json::from_value(value).ok()?;
    super::governed_local(&result)
}

/// One request to the daemon whose pid is `holder`, verified as this
/// connection's authenticated peer.
fn exchange(
    socket: &Path,
    holder: u32,
    operation: &str,
    payload: Value,
    deadline: Instant,
) -> Option<Value> {
    let continuity = Continuity::default();
    let mut session =
        Session::connect_until(socket, deadline, &|| false, Some(&continuity)).ok()?;
    if continuity.identity()?.pid != holder {
        return None;
    }
    let mut request = Request::new(request_id(), operation);
    request.payload = payload;
    session.exchange(&request, &|| false).ok()
}

fn request_id() -> String {
    format!("arc-cursor-guard-{}", std::process::id())
}

fn cursor_on(socket: &Path, deadline: Instant) -> bool {
    let Some(holder) = advertisement::holder(socket, switch::ADVERTISEMENT) else {
        return false;
    };
    let query = switch::GetPluginSwitchRequest {
        vendor: VendorId::Cursor,
    };
    let Ok(payload) = serde_json::to_value(&query) else {
        return false;
    };
    exchange(socket, holder, switch::OPERATION_GET, payload, deadline)
        .and_then(|value| switch::decode_state(&value, &query).ok())
        .is_some_and(|state| state.enabled)
}

/// The Governor holds no advertisement file; the switch holder's daemon is
/// asked, and a peer without the Governor rejects the operation.
fn governor_active(socket: &Path, deadline: Instant) -> bool {
    let Some(holder) = advertisement::holder(socket, switch::ADVERTISEMENT) else {
        return false;
    };
    let query = GetGovernorSwitchRequest::default();
    let Ok(payload) = serde_json::to_value(&query) else {
        return false;
    };
    exchange(socket, holder, OPERATION_GET_SWITCH, payload, deadline)
        .and_then(|value| decode_switch_read_result(&value, &query).ok())
        .is_some_and(|result| result.switch.enabled)
}

fn cursor_resolution(socket: &Path, deadline: Instant) -> Option<CoverageMode> {
    let holder = advertisement::holder(socket, catalogue::ADVERTISEMENT)?;
    let payload = serde_json::to_value(catalogue::CatalogueRequest::default()).ok()?;
    let value = exchange(socket, holder, catalogue::OPERATION_LIST, payload, deadline)?;
    let report = catalogue::decode_report(&value).ok()?;
    report
        .vendors
        .iter()
        .find(|record| record.descriptor.vendor_id == VendorId::Cursor)
        .map(|record| record.mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No advertisement beside a socket: nothing is connected to and the
    /// Guard allows.
    #[test]
    fn an_unadvertised_socket_governs_nothing() {
        let directory = std::env::temp_dir().join(format!(
            "arc-guard-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let socket = directory.join("arc.sock");
        let deadline = Instant::now() + BUDGET;
        assert!(!cursor_on(&socket, deadline));
        assert!(!governor_active(&socket, deadline));
        assert_eq!(cursor_resolution(&socket, deadline), None);
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
