//! `arcctl setup install|uninstall|status` (Phase 5: DEC-023, NFR-016,
//! R-019; SRS §7.1 L598-L609, §7.4 L628-L634; contract
//! `.arc-verify/phase-5-install-release/contract.md`). Lane A owns this
//! module and `setup/**`.
//!
//! Frozen interfaces: the flags below; the ARC-owned state file
//! `arc_core::setup_state_path()` holding one `arc_ipc::setup::SetupStatus`
//! (only `setup install|uninstall` write it; `arc_ipc::setup::read_status`
//! reads it); [`least_privilege_section`] for `arcctl status --json`; the
//! release check `crate::release::verify_api::verify_release(<manifest's
//! directory>, manifest, trusted_key)`; and vendor adapters only through
//! `crate::plugins::{install_user_scope, uninstall_user_scope}`.
//!
//! Install prints the approval notice (OS residency, measurement, plugin
//! hooks, process termination, deletion, what ARC never touches, the undo
//! command) before its first write and proceeds only on `--yes` or an
//! interactive yes; `--dry-run` prints the plan and writes nothing. The
//! login service is a user LaunchAgent registered through the configured
//! launchctl (`ARC_LAUNCHCTL`, default `/bin/launchctl`) as `bootstrap
//! gui/<uid>`; never sudo, never a system domain. Without it (the flag, or a
//! refusal) ARC is installed in least-privilege mode.
use arc_ipc::plugins::VendorId;
use arc_ipc::setup::{
    login_items::LoginItems, LeastPrivilegeReason, ReducedCapability, SetupMode, SetupStatus,
};
use clap::Subcommand;
use std::{path::PathBuf, process::ExitCode};

mod daemon;
mod diagnostic;
mod files;
mod install;
mod launch_agent;
mod notice;
mod paths;
mod uninstall;

#[derive(Debug, Subcommand)]
pub(crate) enum SetupCommand {
    /// Install ARC for this account after showing what it will do
    Install {
        /// Approve the notice without an interactive confirmation
        #[arg(long)]
        yes: bool,
        /// Print the notice and the plan, and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Install without the login service (least-privilege mode)
        #[arg(long)]
        no_login_service: bool,
        /// Verify this release manifest (and the directory holding it)
        /// before any write
        #[arg(long, value_name = "FILE")]
        manifest: Option<PathBuf>,
        /// The pinned trusted-key file the manifest signature must verify
        /// against
        #[arg(long, value_name = "FILE", requires = "manifest")]
        trusted_key: Option<PathBuf>,
        /// Also install this vendor's ARC adapter (repeatable), through
        /// arcctl plugins install <vendor> --scope user
        #[arg(long = "vendor", value_name = "VENDOR", value_parser = parse_vendor)]
        vendors: Vec<VendorId>,
        /// Also copy this arc-desktop bundle into the user-scope prefix
        #[arg(long, value_name = "DIR")]
        bundle: Option<PathBuf>,
        /// Start this installed desktop app at login (a user LaunchAgent
        /// dev.arc.desktop; Settings > Show ARC in Menu Bar / Tray)
        #[arg(long, value_name = "APP")]
        desktop_app: Option<PathBuf>,
    },
    /// Remove ARC completely after showing what it will remove
    Uninstall {
        /// Approve the notice without an interactive confirmation
        #[arg(long)]
        yes: bool,
        /// Print the notice and the plan, and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Keep a redacted uninstall diagnostic of ARC history
        #[arg(long)]
        keep_history: bool,
    },
    /// Report how ARC is installed for this account
    Status {
        #[arg(long)]
        json: bool,
    },
}

fn parse_vendor(value: &str) -> Result<VendorId, String> {
    VendorId::ALL
        .into_iter()
        .find(|vendor| vendor.as_str() == value)
        .ok_or_else(|| {
            let ids: Vec<_> = VendorId::ALL.into_iter().map(VendorId::as_str).collect();
            format!("unknown vendor '{value}'; use one of: {}", ids.join(", "))
        })
}

pub(crate) fn run(command: SetupCommand) -> ExitCode {
    let result = match command {
        SetupCommand::Install {
            yes,
            dry_run,
            no_login_service,
            manifest,
            trusted_key,
            vendors,
            bundle,
            desktop_app,
        } => install::run(&install::Request {
            yes,
            dry_run,
            no_login_service,
            manifest,
            trusted_key,
            vendors,
            bundle,
            desktop_app,
        }),
        SetupCommand::Uninstall {
            yes,
            dry_run,
            keep_history,
        } => uninstall::run(yes, dry_run, keep_history),
        SetupCommand::Status { json } => status(json),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The `least_privilege` section of `arcctl status --json`: the state
/// file's [`SetupStatus`] (`not_installed` when absent). Read without the
/// daemon, so it answers in least-privilege mode too.
pub(crate) fn least_privilege_section() -> Result<SetupStatus, String> {
    let path = arc_core::setup_state_path().map_err(|error| {
        format!("SETUP_STATE_UNAVAILABLE\nCannot locate the ARC setup state ({error}); set HOME or ARC_DB_PATH.")
    })?;
    arc_ipc::setup::read_status(&path).map_err(|error| {
        format!(
            "SETUP_STATE_INVALID\nCannot read {} ({error}). Re-run arcctl setup install --yes to rewrite it.",
            path.display()
        )
    })
}

/// The least-privilege status a reduced install records (R-019).
pub(super) fn least_privilege(reason: LeastPrivilegeReason) -> SetupStatus {
    SetupStatus {
        schema_version: arc_ipc::setup::SCHEMA_VERSION,
        mode: SetupMode::LeastPrivilege,
        reduced: vec![ReducedCapability::LoginService],
        reason: Some(reason),
        recovery_command: Some(arc_ipc::setup::RECOVERY_COMMAND.to_owned()),
    }
}

/// The full-mode status.
pub(super) fn full() -> SetupStatus {
    SetupStatus {
        mode: SetupMode::Full,
        ..SetupStatus::not_installed()
    }
}

/// What a reduced capability means for the user.
pub(super) fn reduced_sentence(capability: ReducedCapability) -> &'static str {
    match capability {
        ReducedCapability::LoginService => {
            "no login service: ARC starts only when you open it, not when you log in"
        }
    }
}

pub(super) fn reason_sentence(reason: LeastPrivilegeReason) -> &'static str {
    match reason {
        LeastPrivilegeReason::Flag => "installed with --no-login-service",
        LeastPrivilegeReason::LaunchctlRefused => {
            "launchctl refused to register ARC's login service"
        }
    }
}

/// `setup status --json`: the state file's [`SetupStatus`] plus the two
/// login items (switch-catalogue contract; `startup.daemon`,
/// `startup.desktop`), observed from the plists under HOME.
#[derive(serde::Serialize)]
struct StatusReport<'a> {
    #[serde(flatten)]
    status: &'a SetupStatus,
    login_items: LoginItems,
}

fn status(json: bool) -> Result<(), String> {
    let status = least_privilege_section()?;
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .filter(|home| home.is_absolute());
    let login_items = LoginItems::observe(home.as_deref());
    if json {
        let report = StatusReport {
            status: &status,
            login_items,
        };
        let text = serde_json::to_string(&report).map_err(|_| "LOCAL_PREPARATION_FAILED")?;
        println!("{text}");
        return Ok(());
    }
    // The login items follow the mode line; the recovery line stays last.
    let text = status_text(&status);
    let (mode, rest) = text.split_once('\n').unwrap_or((&text, ""));
    print!("{mode}\n{}{rest}", login_items_text(&login_items));
    Ok(())
}

/// The two login items in the human `setup status` (switch catalogue).
fn login_items_text(items: &LoginItems) -> String {
    let state = |installed: Option<bool>| match installed {
        Some(true) => "installed",
        Some(false) => "not installed",
        None => "unknown (HOME is not set)",
    };
    format!(
        "Login item {}: {} (Start Governor at Login)\nLogin item {}: {} (Show ARC in Menu Bar / Tray)\n",
        items.daemon.label,
        state(items.daemon.plist_installed),
        items.desktop.label,
        state(items.desktop.plist_installed),
    )
}

fn status_text(status: &SetupStatus) -> String {
    let mode = match status.mode {
        SetupMode::NotInstalled => "not_installed",
        SetupMode::Full => "full",
        SetupMode::LeastPrivilege => "least_privilege",
    };
    let mut text = format!("ARC setup: {mode}\n");
    for capability in &status.reduced {
        text.push_str(&format!("Reduced: {}\n", reduced_sentence(*capability)));
    }
    if let Some(reason) = status.reason {
        text.push_str(&format!("Reason: {}\n", reason_sentence(reason)));
    }
    if let Some(command) = &status.recovery_command {
        text.push_str(&format!("Recover full mode: {command}\n"));
    }
    if status.mode == SetupMode::NotInstalled {
        text.push_str("Install: arcctl setup install\n");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_text_names_each_reduced_capability_reason_and_recovery() {
        let text = status_text(&least_privilege(LeastPrivilegeReason::LaunchctlRefused));
        assert_eq!(
            text,
            "ARC setup: least_privilege\n\
             Reduced: no login service: ARC starts only when you open it, not when you log in\n\
             Reason: launchctl refused to register ARC's login service\n\
             Recover full mode: arcctl setup install --yes\n"
        );
        assert!(least_privilege(LeastPrivilegeReason::Flag).is_valid());
        assert!(full().is_valid());
        assert_eq!(status_text(&full()), "ARC setup: full\n");
        assert!(
            status_text(&SetupStatus::not_installed()).ends_with("Install: arcctl setup install\n")
        );
        assert!(parse_vendor("claude-code").is_ok());
        // One label set: the status report and the launchctl helper agree.
        assert_eq!(
            arc_ipc::setup::login_items::DAEMON_LABEL,
            arc_platform::launchctl::DAEMON_LABEL
        );
        assert_eq!(
            arc_ipc::setup::login_items::DESKTOP_LABEL,
            arc_platform::launchctl::DESKTOP_LABEL
        );
        assert!(parse_vendor("nope").unwrap_err().contains("claude-code"));
        assert_eq!(
            login_items_text(&LoginItems::observe(None)),
            "Login item dev.arc.daemon: unknown (HOME is not set) (Start Governor at Login)\n\
             Login item dev.arc.desktop: unknown (HOME is not set) (Show ARC in Menu Bar / Tray)\n"
        );
    }
}
