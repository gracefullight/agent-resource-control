//! The `--keep-history` uninstall diagnostic (SRS §7.4 L634): ARC's own
//! record only. Every field is an ARC-defined enum, count, version or
//! timestamp; no path, argument, command, environment value, host or
//! account name and no conversation text is ever written, so there is
//! nothing personal to redact.
use super::paths::LABEL;
use arc_ipc::{
    plugins::VendorId,
    setup::{LeastPrivilegeReason, SetupMode, SetupStatus},
};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) const KIND: &str = "arc.uninstall.diagnostic";

/// One uninstall's outcome, as the diagnostic and the summary report it.
#[derive(Debug, Default, Clone, Serialize)]
pub(super) struct Outcome {
    pub(super) login_service_removed: bool,
    pub(super) daemon_stopped: bool,
    pub(super) socket_removed: bool,
    pub(super) anchor_removed: bool,
    pub(super) adapters_removed: Vec<&'static str>,
    pub(super) arc_files_removed: usize,
    pub(super) managed_jobs_left_running: usize,
}

#[derive(Debug, Serialize)]
struct Diagnostic<'a> {
    schema_version: u32,
    kind: &'static str,
    arc_version: &'static str,
    protocol_version: u32,
    login_service_label: &'static str,
    uninstalled_at_ms: u64,
    install_mode: &'static str,
    least_privilege_reason: Option<&'static str>,
    outcome: &'a Outcome,
}

fn mode(status: &SetupStatus) -> &'static str {
    match status.mode {
        SetupMode::NotInstalled => "not_installed",
        SetupMode::Full => "full",
        SetupMode::LeastPrivilege => "least_privilege",
    }
}

fn reason(status: &SetupStatus) -> Option<&'static str> {
    status.reason.map(|reason| match reason {
        LeastPrivilegeReason::Flag => "flag",
        LeastPrivilegeReason::LaunchctlRefused => "launchctl_refused",
    })
}

/// The diagnostic's bytes.
pub(super) fn render(status: &SetupStatus, outcome: &Outcome) -> Vec<u8> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default();
    let diagnostic = Diagnostic {
        schema_version: 1,
        kind: KIND,
        arc_version: env!("CARGO_PKG_VERSION"),
        protocol_version: arc_ipc::PROTOCOL_VERSION,
        login_service_label: LABEL,
        uninstalled_at_ms: now,
        install_mode: mode(status),
        least_privilege_reason: reason(status),
        outcome,
    };
    let mut bytes = serde_json::to_vec_pretty(&diagnostic).expect("diagnostic serializes");
    bytes.push(b'\n');
    bytes
}

/// The adapter ids in the outcome are ARC's own vendor ids.
pub(super) fn vendor_id(vendor: VendorId) -> &'static str {
    vendor.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_diagnostic_holds_only_arc_enums_counts_and_versions() {
        let outcome = Outcome {
            login_service_removed: true,
            adapters_removed: vec![vendor_id(VendorId::ClaudeCode)],
            arc_files_removed: 4,
            managed_jobs_left_running: 1,
            ..Outcome::default()
        };
        let status = super::super::least_privilege(LeastPrivilegeReason::Flag);
        let value: serde_json::Value = serde_json::from_slice(&render(&status, &outcome)).unwrap();
        assert_eq!(value["kind"], KIND);
        assert_eq!(value["install_mode"], "least_privilege");
        assert_eq!(value["least_privilege_reason"], "flag");
        assert_eq!(value["outcome"]["adapters_removed"][0], "claude-code");
        assert_eq!(value["outcome"]["managed_jobs_left_running"], 1);
        let text = value.to_string();
        assert!(!text.contains('/'), "no path: {text}");
    }
}
