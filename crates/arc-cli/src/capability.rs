//! The `resource_control` section of `arcctl status --json` and `arcctl
//! daemon status --json` (Phase 5: ADR-012; SRS §6 L582-L586, §18.2
//! L2468-L2472; contract `.arc-verify/phase-5-install-release/contract.md`).
//!
//! [`resource_control_section`] reads the daemon's `daemon.capabilities`
//! (`arc_ipc::resource_control`) over `socket` and returns the validated
//! reply: each control is `supported`, `partial` or `unsupported`, a hard
//! limit is never `partial`, and a capability the platform does not enforce
//! is `unsupported`, never `0%`.
use arc_ipc::resource_control::{decode_result, DaemonCapabilities, OPERATION_CAPABILITIES};
use serde_json::json;
use std::path::Path;

/// A daemon that does not serve `daemon.capabilities`.
pub(crate) const NOT_SUPPORTED: &str = "UNSUPPORTED_CAPABILITY\nThis daemon does not serve daemon.capabilities. Use matching arcctl and daemon versions.";

/// The daemon's resource-control capabilities.
pub(crate) fn resource_control_section(socket: &Path) -> Result<DaemonCapabilities, String> {
    let value = crate::sweep::exchange(
        socket,
        OPERATION_CAPABILITIES,
        json!({}),
        crate::sweep::READ,
    )
    .map_err(|code| {
        if code == arc_ipc::sweep::ERROR_UNSUPPORTED {
            NOT_SUPPORTED.to_owned()
        } else {
            code
        }
    })?;
    decode_result(&value).map_err(|_| crate::IPC_ERROR.to_owned())
}
