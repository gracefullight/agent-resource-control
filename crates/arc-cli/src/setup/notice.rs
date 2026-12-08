//! The install and uninstall approval notices (DEC-023 L107, §7.1 item 2,
//! §7.4) and the one confirmation rule: `--yes`, or an interactive `y` at a
//! `[y/N]` prompt that defaults to No. Without a terminal and without
//! `--yes`, nothing is written and the command fails with the next step.
use super::paths::{SetupPaths, LABEL};
use arc_ipc::plugins::VendorId;
use std::{
    io::{self, BufRead, Write},
    path::Path,
};

/// Printed by both notices: the boundary ARC never crosses (§7.4).
pub(super) const NEVER: &str =
    "ARC never touches your projects, browser profiles, chats or other products' plugin settings.";

/// The install notice: one line per approval, at most 12 lines.
pub(super) fn install(login_service: bool, vendors: &[VendorId], desktop: Option<&Path>) -> String {
    let mut residency = if login_service {
        format!("1. Run in the background: a login service (user LaunchAgent {LABEL}) starts arc-daemon when you log in.")
    } else {
        "1. No login service (--no-login-service): ARC starts only when you open it.".to_owned()
    };
    if let Some(app) = desktop {
        residency.push_str(&format!(
            "\n   Open {} when you log in (user LaunchAgent {}).",
            app.display(),
            arc_platform::launchctl::DESKTOP_LABEL
        ));
    }
    let hooks = if vendors.is_empty() {
        "3. Plugin hooks: none selected now; add one later with arcctl plugins install <vendor>."
            .to_owned()
    } else {
        let ids: Vec<_> = vendors.iter().map(|v| v.as_str()).collect();
        format!(
            "3. Add ARC plugin hooks for: {} (through arcctl plugins install <vendor>).",
            ids.join(", ")
        )
    };
    format!(
        "ARC setup notice. Nothing has been written yet. Approving lets ARC:\n\
         {residency}\n\
         2. Measure local CPU, memory and process resources on this Mac; measurements stay on it.\n\
         {hooks}\n\
         4. Stop processes only after an identity check, and only agent-owned jobs ARC manages.\n\
         5. Delete files automatically only in ARC-owned or verified agent-owned paths.\n\
         {NEVER}\n\
         Undo: arcctl setup uninstall\n"
    )
}

/// The uninstall notice, in the install notice's shape.
pub(super) fn uninstall(paths: &SetupPaths, keep_history: bool) -> String {
    let history = if keep_history {
        "Kept: running managed jobs keep running; a redacted diagnostic of ARC's own record (--keep-history)."
    } else {
        "Kept: running managed jobs keep running. No diagnostic is kept (add --keep-history to keep one)."
    };
    format!(
        "ARC uninstall notice. Nothing has been removed yet. Approving removes:\n\
         1. The login service: launchctl bootout {service}, then its plist{desktop}.\n\
         2. ARC's IPC: stops arc-daemon, then removes its socket and instance anchor.\n\
         3. ARC-only plugin hooks of every installed adapter (through arcctl plugins uninstall).\n\
         4. ARC files: the installed binaries, the ARC database and setup state.\n\
         {history}\n\
         {NEVER}\n",
        service = paths.service(),
        desktop = if paths.desktop_plist().exists() {
            format!("; the desktop login item {}", paths.desktop_service())
        } else {
            String::new()
        }
    )
}

/// The outcome of the confirmation step.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Approval {
    Approved,
    Declined,
}

/// Print `notice`, then approve on `yes`, else ask on a terminal; without
/// a terminal, fail. `verb` names the action ("install", "uninstall").
pub(super) fn confirm(notice: &str, yes: bool, verb: &str) -> Result<Approval, String> {
    let mut out = io::stdout().lock();
    let _ = out.write_all(notice.as_bytes());
    let _ = out.flush();
    if yes {
        return Ok(Approval::Approved);
    }
    // SAFETY: isatty only inspects the descriptor.
    if unsafe { libc::isatty(libc::STDIN_FILENO) } != 1 {
        return Err(format!(
            "SETUP_CONFIRMATION_REQUIRED\nStandard input is not a terminal, so the notice above was not approved. \
Re-run with --yes to approve it, or --dry-run to preview. Nothing was {}.",
            if verb == "install" { "written" } else { "removed" }
        ));
    }
    let _ = write!(out, "Proceed with {verb}? [y/N] ");
    let _ = out.flush();
    drop(out);
    let mut answer = String::new();
    let _ = io::stdin().lock().read_line(&mut answer);
    Ok(parse_answer(&answer))
}

fn parse_answer(answer: &str) -> Approval {
    match answer.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Approval::Approved,
        _ => Approval::Declined,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_state_every_approval_within_twelve_lines_and_default_to_no() {
        let text = install(
            true,
            &[VendorId::ClaudeCode],
            Some(Path::new("/Applications/ARC.app")),
        );
        assert!(text.lines().count() <= 12, "{text}");
        assert!(text.contains(
            "Open /Applications/ARC.app when you log in (user LaunchAgent dev.arc.desktop)."
        ));
        for phrase in [
            "login service",
            "Measure local CPU",
            "claude-code",
            "Stop processes only after an identity check",
            "Delete files automatically only",
            NEVER,
            "Undo: arcctl setup uninstall",
        ] {
            assert!(text.contains(phrase), "{phrase}: {text}");
        }
        assert!(install(false, &[], None).contains("No login service"));
        assert!(install(false, &[], None).contains("none selected"));
        for (answer, approval) in [
            ("y\n", Approval::Approved),
            ("YES\n", Approval::Approved),
            ("\n", Approval::Declined),
            ("n\n", Approval::Declined),
            ("", Approval::Declined),
        ] {
            assert_eq!(parse_answer(answer), approval, "{answer:?}");
        }
    }
}
