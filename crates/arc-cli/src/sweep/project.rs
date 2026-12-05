//! Lane A: `arcctl sweep roots ...` (SWP-026). Every roots command first
//! negotiates `sweep.capabilities` and refuses to send any `sweep.roots`
//! request unless the daemon advertises `sweep.v1`. `add` prints the scope
//! and permanent-deletion notice once, before the write, naming the
//! canonical path and the current Delete Unused Dependencies state; a
//! folder that is already registered gets no second notice. `list` shows
//! each folder's state, scan times and the daemon's per-root figures
//! ([`render`]).
use super::{exchange, READ};
use arc_ipc::{
    governor::GovernorSwitchKey,
    sweep::{
        self as wire,
        project::{
            decode_roots_result, registration_notice, roots_error_message, RootsRequest,
            RootsResult,
        },
    },
};
use serde_json::{json, Value};
use std::{io::Write, path::Path};

mod render;

/// Said when the daemon does not advertise `sweep.v1`; nothing was sent.
const UNSUPPORTED_HELP: &str = "The daemon does not advertise sweep.v1, so no folder was changed: \
     update ARC so arcctl and arc-daemon are the same version, restart the daemon, and retry.";

/// Ask the daemon what it serves, before any `sweep.roots` request. A reply
/// that is not exactly the supported advertisement is refused, so an
/// unknown or malformed daemon can never receive a mutation.
fn negotiate(socket: &Path) -> Result<(), String> {
    let unsupported = || format!("{}\n{UNSUPPORTED_HELP}", wire::ERROR_UNSUPPORTED);
    let value =
        exchange(socket, wire::OPERATION_CAPABILITIES, Value::Null, READ).map_err(|code| {
            if code == wire::ERROR_UNSUPPORTED {
                unsupported()
            } else {
                code
            }
        })?;
    wire::decode_capabilities(&value)
        .map(|_| ())
        .map_err(|_| unsupported())
}

fn call(socket: &Path, request: &RootsRequest) -> Result<RootsResult, String> {
    let value = exchange(socket, wire::OPERATION_ROOTS, json!(request), READ).map_err(|code| {
        match roots_error_message(&code) {
            Some(message) => format!("{code}\n{message}"),
            None => code,
        }
    })?;
    decode_roots_result(&value).map_err(str::to_owned)
}

pub(super) fn roots(socket: &Path, request: RootsRequest, json_output: bool) -> Result<(), String> {
    // Before the first `sweep.roots` request of any action, list included.
    negotiate(socket)?;
    let request = match request {
        RootsRequest::Add { path } => {
            // Display the folder as the daemon will store it; the daemon
            // canonicalizes and validates it again.
            let path = std::fs::canonicalize(&path)
                .ok()
                .and_then(|path| path.into_os_string().into_string().ok())
                .unwrap_or(path);
            let registered = call(socket, &RootsRequest::List {})?
                .roots
                .iter()
                .any(|root| root.path == path);
            if !registered {
                let dependency_dirs =
                    crate::switch::read(socket, GovernorSwitchKey::SweeperDependencyDirs)?
                        .switch
                        .enabled;
                let notice = registration_notice(&path, dependency_dirs);
                if json_output {
                    eprintln!("{notice}");
                } else {
                    println!("{notice}");
                    std::io::stdout()
                        .flush()
                        .map_err(|error| error.to_string())?;
                }
            }
            RootsRequest::Add { path }
        }
        request => request,
    };
    let result = call(socket, &request)?;
    if json_output {
        println!("{}", json!(result));
        return Ok(());
    }
    if request.is_mutation() {
        let verb = match (&request, result.changed) {
            (_, false) => "No change",
            (RootsRequest::Add { .. }, true) => "Registered",
            (RootsRequest::Remove { .. }, true) => "Removed",
            (RootsRequest::Pause { .. }, true) => "Paused",
            _ => "Resumed",
        };
        println!("{verb}: {}", request.path().unwrap_or_default());
    }
    render::print(&result);
    Ok(())
}
