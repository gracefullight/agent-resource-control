//! Lane C: `arcctl plugins health [--json] [--project <dir>]` (VND-012).
//!
//! For each registered vendor (`switch::SWITCHABLE`) whose hook is installed
//! in HOME (or the project), runs only the ARC entry its adapter's
//! recogniser identifies (`VendorAdapter::scan_hook`), exactly as the vendor's settings file
//! records it, with a contract-derived PreToolUse probe for an offline
//! `cargo build` stub ([`probe`]). It confirms the execute path (the hook
//! returns ARC's `hook-exec` command) and the observe path (the returned
//! command runs, the running daemon records exactly one new job and the stub
//! runs once). A vendor whose switch the daemon reports OFF is `off` and is
//! not probed. A Cursor Guard-grade entry (beforeShellExecution) is probed
//! with that event: its execute path is the denial naming ARC's `exec`
//! command, which the observe path then runs ([`probe::run_guard`]).
//! Another entry in the settings file is never run or printed;
//! only its position appears in an override warning ([`super::override_scan`]).
//! Health never starts a daemon: none running is a `fail` at the daemon step.
//! Exits non-zero when any vendor fails.
use super::override_scan::{self, Scan};
use arc_ipc::{
    client::advertisement,
    plugins::{
        self as wire,
        health::{
            HealthReport, HealthScope, HealthState, HealthStep, VendorHealth, SCHEMA_VERSION,
        },
        switch, VendorId,
    },
    Request, PROTOCOL_VERSION, STATUS_OK,
};
use std::{
    fmt::Write,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

#[path = "health/probe.rs"]
mod probe;

const INVALID_PROJECT: &str = "PLUGINS_HEALTH_INVALID_PROJECT";
pub(super) const CLEAN: &str = "No later hook overrides ARC";

/// Where a vendor's settings file is looked up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Location {
    User,
    Project(PathBuf),
}

/// The exact install command for `vendor` in `location`.
fn install_command(vendor: VendorId, location: &Location) -> String {
    let spelling = crate::hooks::Vendor::from_id(vendor).adapter().spelling();
    match location {
        Location::User => format!("arcctl hooks install {spelling} --scope user"),
        Location::Project(dir) => format!(
            "arcctl hooks install {spelling} --scope workspace --workspace '{}'",
            dir.to_string_lossy().replace('\'', "'\\''")
        ),
    }
}

fn fail(step: HealthStep, reason: impl Into<String>, fix: impl Into<String>) -> HealthState {
    let bound = |text: String| {
        let mut text: String = text.chars().filter(|c| !c.is_control()).collect();
        while text.len() > wire::health::MAX_HEALTH_TEXT_BYTES {
            text.pop();
        }
        text
    };
    HealthState::Fail {
        failed_step: step,
        reason: bound(reason.into()),
        fix: bound(fix.into()),
    }
}

/// The daemon's switch for `vendor`, when that daemon serves the read.
fn switch_off(socket: &Path, daemon: u32, vendor: VendorId) -> bool {
    if advertisement::holder(socket, switch::ADVERTISEMENT) != Some(daemon) {
        return false;
    }
    let query = switch::GetPluginSwitchRequest { vendor };
    let mut request = Request::new(crate::request_id(), switch::OPERATION_GET);
    request.payload = serde_json::json!(query);
    let Ok(mut stream) = UnixStream::connect(socket) else {
        return false;
    };
    let timeout = Some(Duration::from_secs(2));
    if stream.set_read_timeout(timeout).is_err() || stream.set_write_timeout(timeout).is_err() {
        return false;
    }
    arc_ipc::exchange(&mut stream, &request)
        .ok()
        .filter(|r| r.protocol_version == PROTOCOL_VERSION && r.status == STATUS_OK)
        .and_then(|r| r.result)
        .and_then(|value| switch::decode_state(&value, &query).ok())
        .is_some_and(|state| !state.enabled)
}

fn vendor_health(vendor: VendorId, location: &Location, socket: Option<&Path>) -> VendorHealth {
    let not_installed = |health| VendorHealth {
        vendor,
        health,
        probe_job_id: None,
        override_warnings: Vec::new(),
    };
    let fix = install_command(vendor, location);
    let Some(settings) = override_scan::settings_file(vendor, location) else {
        return not_installed(HealthState::NotInstalled);
    };
    let entry = match override_scan::scan(vendor, &settings) {
        Scan::NotInstalled => return not_installed(HealthState::NotInstalled),
        Scan::Unreadable(path) => {
            return not_installed(fail(
                HealthStep::HookCommand,
                format!("{} cannot be read as JSON", path.display()),
                fix,
            ))
        }
        Scan::Installed(entry) => entry,
    };
    let mut result = VendorHealth {
        vendor,
        health: HealthState::Pass,
        probe_job_id: None,
        override_warnings: entry.warnings.clone(),
    };
    let daemon = socket.and_then(|s| advertisement::holder(s, wire::ADVERTISEMENT).map(|p| (s, p)));
    let Some((socket, pid)) = daemon else {
        result.health = fail(
            HealthStep::Daemon,
            format!(
                "No ARC daemon is running at {}; health starts none",
                socket.map_or("the ARC socket".into(), |s| s.display().to_string())
            ),
            "Start the ARC daemon (arc-daemon), then run arcctl plugins health again",
        );
        return result;
    };
    if switch_off(socket, pid, vendor) {
        result.health = HealthState::Off;
        return result;
    }
    let probed = if entry.guard {
        probe::run_guard(&entry.command, socket)
    } else {
        probe::run(vendor, &entry.command, socket)
    };
    match probed {
        Ok(job) => result.probe_job_id = Some(job),
        Err((step, reason)) => {
            let fix = match step {
                HealthStep::Daemon => {
                    "Start the ARC daemon (arc-daemon), then run arcctl plugins health again".into()
                }
                HealthStep::ObservePath => {
                    "Check arcctl job status, then run arcctl plugins health again".into()
                }
                HealthStep::HookCommand | HealthStep::ExecutePath => fix,
            };
            result.health = fail(step, reason, fix);
        }
    }
    result
}

pub(super) fn report(location: &Location, socket: Option<&Path>) -> HealthReport {
    HealthReport {
        schema_version: SCHEMA_VERSION,
        scope: match location {
            Location::User => HealthScope::User,
            Location::Project(_) => HealthScope::Workspace,
        },
        vendors: switch::SWITCHABLE
            .iter()
            .map(|vendor| vendor_health(*vendor, location, socket))
            .collect(),
    }
}

fn step(step: HealthStep) -> &'static str {
    match step {
        HealthStep::HookCommand => "hook command",
        HealthStep::ExecutePath => "execute path",
        HealthStep::Daemon => "daemon",
        HealthStep::ObservePath => "observe path",
    }
}

pub(super) fn render(report: &HealthReport) -> String {
    let mut out = String::new();
    for vendor in &report.vendors {
        let name = vendor.vendor.display_name();
        let line = match &vendor.health {
            HealthState::Pass => format!(
                "{name}: Pass · probe job {}",
                vendor.probe_job_id.as_deref().unwrap_or("unavailable")
            ),
            HealthState::Fail {
                failed_step,
                reason,
                fix,
            } => format!(
                "{name}: Fail at {} · {reason}. Fix: {fix}",
                step(*failed_step)
            ),
            HealthState::NotInstalled => format!("{name}: Not installed"),
            HealthState::Off => {
                format!(
                    "{name}: Off · ARC is paused for this vendor; the hook passes commands through"
                )
            }
        };
        let _ = writeln!(out, "{line}");
        if !matches!(vendor.health, HealthState::NotInstalled) {
            if vendor.override_warnings.is_empty() {
                let _ = writeln!(out, "  {CLEAN}");
            }
            for warning in &vendor.override_warnings {
                let _ = writeln!(out, "  {}", override_scan::message(warning));
            }
        }
    }
    out
}

fn location(project: Option<&Path>) -> Result<Location, ()> {
    let Some(project) = project else {
        return Ok(Location::User);
    };
    let absolute = if project.is_absolute() {
        project.to_path_buf()
    } else {
        std::env::current_dir().map_err(|_| ())?.join(project)
    };
    absolute
        .is_dir()
        .then_some(Location::Project(absolute))
        .ok_or(())
}

pub(super) fn run(json: bool, project: Option<&Path>) -> ExitCode {
    let Ok(location) = location(project) else {
        eprintln!("{INVALID_PROJECT}: --project must name an existing directory; nothing was run.");
        return ExitCode::from(2);
    };
    let socket = arc_core::socket_path().ok();
    let report = report(&location, socket.as_deref());
    debug_assert!(report.is_valid());
    if json {
        println!("{}", serde_json::json!(report));
    } else {
        print!("{}", render(&report));
    }
    if report
        .vendors
        .iter()
        .any(|v| matches!(v.health, HealthState::Fail { .. }))
    {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
