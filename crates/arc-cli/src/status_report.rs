//! `arcctl status [--json]` and its alias `arcctl daemon status [--json]`
//! (Phase 5 contract, frozen; R-019, ADR-012).
//!
//! Text output is the existing liveness line. `--json` prints one
//! [`StatusReport`]: the daemon's liveness and protocol, the
//! `least_privilege` section (`crate::setup::least_privilege_section`, Lane
//! A; read without the daemon) and the `resource_control` section
//! (`crate::capability::resource_control_section`, Lane C; `null` when the
//! daemon is unavailable). With the daemon unavailable the report is still
//! printed and the command exits non-zero with `DAEMON_UNAVAILABLE`. A
//! section that cannot be read fails the command with its message.
use crate::{doctor, request, PROTOCOL_INCOMPATIBLE};
use arc_ipc::{
    resource_control::DaemonCapabilities, setup::SetupStatus, OPERATION_HELLO, PROTOCOL_VERSION,
    STATUS_OK,
};
use serde::Serialize;
use std::path::Path;

pub(crate) const SCHEMA_VERSION: u32 = 1;

/// Whether the resident daemon answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DaemonState {
    Running,
    Unavailable,
}

/// The `--json` report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct StatusReport {
    pub(crate) schema_version: u32,
    pub(crate) daemon: DaemonState,
    /// The daemon's protocol version; `null` when it is unavailable.
    pub(crate) protocol_version: Option<u32>,
    pub(crate) least_privilege: SetupStatus,
    /// `null` when the daemon is unavailable.
    pub(crate) resource_control: Option<DaemonCapabilities>,
}

/// `arcctl status` / `arcctl daemon status`.
pub(crate) fn run(socket: &Path, json: bool) -> Result<(), String> {
    if !json {
        return text(socket).map_err(str::to_owned);
    }
    let hello = hello(socket);
    let least_privilege = crate::setup::least_privilege_section()?;
    let resource_control = match hello {
        Ok(()) => Some(crate::capability::resource_control_section(socket)?),
        Err(_) => None,
    };
    let report = StatusReport {
        schema_version: SCHEMA_VERSION,
        daemon: if hello.is_ok() {
            DaemonState::Running
        } else {
            DaemonState::Unavailable
        },
        protocol_version: hello.is_ok().then_some(PROTOCOL_VERSION),
        least_privilege,
        resource_control,
    };
    println!(
        "{}",
        serde_json::to_string(&report).map_err(|_| "LOCAL_PREPARATION_FAILED")?
    );
    hello.map_err(str::to_owned)
}

/// The daemon answered `daemon.hello` with protocol 1.
fn hello(socket: &Path) -> Result<(), &'static str> {
    hello_result(socket).map(|_| ())
}

fn hello_result(socket: &Path) -> Result<serde_json::Value, &'static str> {
    let response = request(socket, OPERATION_HELLO)?;
    if response.status != STATUS_OK || response.protocol_version != PROTOCOL_VERSION {
        return Err(PROTOCOL_INCOMPATIBLE);
    }
    let result = response.result.ok_or(PROTOCOL_INCOMPATIBLE)?;
    if result["protocol_version"].as_u64() != Some(u64::from(PROTOCOL_VERSION)) {
        return Err(PROTOCOL_INCOMPATIBLE);
    }
    Ok(result)
}

/// The existing liveness line.
fn text(socket: &Path) -> Result<(), &'static str> {
    let result = hello_result(socket)?;
    println!(
        "running. Socket: {}. Protocol: 1. {}",
        socket.display(),
        doctor::sweeper(Some(&result))
    );
    Ok(())
}
