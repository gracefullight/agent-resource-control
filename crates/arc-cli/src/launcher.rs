//! Lane A: `arcctl launch <vendor> -- <agent argv>`, the Managed Launcher
//! fallback grade (ADR-006 item 3, R-001 item 3; contract decision D3).
//!
//! The agent CLI runs once through the managed-exec spawn, signal and exit
//! path ([`managed`], inside `exec`): its argv, cwd, environment and stdio
//! are inherited unchanged, a signal sent to the launcher is forwarded to
//! it, and the launcher exits with its status (re-raising a signal that
//! ended it). The run is a lifecycle-only job, never a Traffic permit, so
//! an `arcctl exec` build inside the agent's tree is admitted on its own.
//! The job carries the declared vendor and a fresh session key, so the
//! daemon records it under that vendor and the Meter groups the job's
//! tree-sampled CPU there (`arcctl meter summary --by vendor`). The
//! native-attribution section counts the tree Proven to that vendor: a
//! RUNNING launch registration with its verified child, declared vendor
//! and session and no hook overhead is a lifecycle root of arc-storage
//! `attribution::managed_roots`, without a Traffic lease that the agent's
//! own builds could otherwise reuse through lineage.
//! The session is reported `opened` before the spawn and `closed` after the
//! launcher exits, on every exit path ([`session`]).
//!
//! The vendor is the one the user declares: ARC does not verify which
//! program the argv names. The claim is "process tree launched by ARC,
//! vendor as declared by the user". With the daemon unreachable the agent
//! still starts exactly once, with the managed-exec outage notice.
use arc_ipc::jobs::usage::Vendor;
use clap::Args;
use std::{ffi::OsString, process::ExitCode};

#[path = "launcher/session.rs"]
mod session;

pub(crate) const USAGE: &str = "arcctl launch <VENDOR> -- <PROGRAM> [ARG...]";
pub(crate) const AFTER_HELP: &str = "VENDOR is a vendor wire id (claude-code, codex, cursor, antigravity, grok-build, kiro, qwen-code, deepseek-harness, pi, command-code, opencode) or claude.

Examples:
  arcctl launch cursor -- cursor-agent --print 'fix the failing test'
  arcctl launch claude -- claude
  arcctl launch codex -- codex exec 'run the tests'

ARC records the launched process tree under the vendor you name; it does not check which program you run.
The agent's builds still go through arcctl exec or the installed hooks; the launch itself never holds a build slot.";

#[derive(Debug, Args)]
pub(crate) struct LaunchArgs {
    /// A vendor wire id or its alias (see below)
    #[arg(value_name = "VENDOR")]
    pub(crate) vendor: String,
    #[arg(required = true, num_args = 1.., last = true, value_name = "PROGRAM")]
    pub(crate) argv: Vec<OsString>,
}

/// The declared vendor, by wire id or alias, when its registered adapter
/// offers the Managed Launcher (`VendorAdapter::launcher`).
pub(crate) fn vendor(name: &str) -> Option<Vendor> {
    crate::hooks::Vendor::parse(name)?
        .adapter()
        .launcher()
        .map(|spec| spec.vendor)
}

/// The vendors `arcctl launch` accepts, as the refusal lists them.
fn vendor_names() -> String {
    crate::hooks::registry::spellings()
}

pub(crate) fn run(args: LaunchArgs) -> ExitCode {
    let Some(vendor) = vendor(&args.vendor) else {
        eprintln!(
            "LAUNCH_UNKNOWN_VENDOR\n'{}' is not a vendor ARC launches; valid names: {}. Nothing was started.",
            args.vendor.escape_debug(),
            vendor_names()
        );
        return ExitCode::from(2);
    };
    let Some(key) = session::key() else {
        eprintln!("LAUNCH_PREPARATION_FAILED\nCannot allocate a session key; nothing was started.");
        return ExitCode::FAILURE;
    };
    // Before anything else: the watcher reports `closed` after this
    // process exits, whatever ends it.
    session::watch_close(vendor, &key);
    session::report(vendor, &key, arc_ipc::audit::SessionEvent::Opened);
    crate::exec::launch_managed(args.argv, vendor, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_vendors_accept_both_spellings_and_nothing_else() {
        assert_eq!(vendor("claude"), Some(Vendor::ClaudeCode));
        assert_eq!(vendor("claude-code"), Some(Vendor::ClaudeCode));
        assert_eq!(vendor("codex"), Some(Vendor::Codex));
        assert_eq!(vendor("cursor"), Some(Vendor::Cursor));
        // Every registered vendor is launched under its own stored id.
        for id in arc_ipc::plugins::VendorId::ALL {
            assert_eq!(
                vendor(id.as_str()),
                Some(Vendor::from_vendor_id(id)),
                "{id:?}"
            );
        }
        for other in [
            "Cursor",
            "Kiro",
            "kiro-cli",
            "",
            "cursor-agent",
            "claude code",
        ] {
            assert_eq!(vendor(other), None, "{other}");
        }
        assert!(vendor_names().starts_with("claude, claude-code, codex, cursor, "));
        assert!(AFTER_HELP.contains("arcctl launch cursor -- cursor-agent"));
    }
}
