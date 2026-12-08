//! `arcctl setup uninstall` (SRS §7.4 L628-L634, NFR-016).
//!
//! After the same-shaped approval: `bootout` ARC's own label and remove its
//! plist; stop arc-daemon (the anchor owner, identity-checked); remove ARC's
//! hook entries of every installed adapter through the existing
//! transactional uninstalls; remove the IPC socket and instance anchor and
//! ARC's files. Running managed jobs are counted, never signalled. A step
//! that fails is named, the command exits non-zero, and a re-run finishes
//! the job; with nothing left, a re-run is a no-op success. The desktop
//! login item `dev.arc.desktop` (switch catalogue Lane B), when present, is
//! booted out and removed beside the login service; the running app is
//! never stopped.
use super::{
    daemon,
    diagnostic::{self, Outcome},
    files, launch_agent, notice,
    notice::Approval,
    paths::SetupPaths,
};
use crate::hooks::{registry::hook_scan::HookScan, HooksCommand, Scope, Vendor};
use arc_ipc::{plugins::VendorId, setup::SetupStatus};
use std::{fmt::Write as _, path::PathBuf, process::ExitCode};

/// ARC-owned entries beside an overridden database path.
const DATA_ENTRIES: [&str; 2] = ["diagnostics", "sweep-staging"];
/// Name prefixes of the daemon's standing advertisement and witness files
/// beside an overridden socket path.
const SOCKET_SIDECARS: [&str; 4] = [".meter-", ".plugins-", ".traffic-", ".client-identity-"];

pub(super) fn run(yes: bool, dry_run: bool, keep_history: bool) -> Result<(), String> {
    let paths = SetupPaths::resolve()?;
    // A damaged state file never blocks removal.
    let status =
        arc_ipc::setup::read_status(&paths.state).unwrap_or_else(|_| SetupStatus::not_installed());
    let notice = notice::uninstall(&paths, keep_history);
    if dry_run {
        print!("{notice}{}", plan(&paths));
        println!("Dry run: nothing was removed.");
        return Ok(());
    }
    if notice::confirm(&notice, yes, "uninstall")? == Approval::Declined {
        return Err("SETUP_CANCELLED\nUninstall was not approved. Nothing was removed.".into());
    }
    let mut outcome = Outcome {
        managed_jobs_left_running: daemon::managed_jobs(),
        ..Outcome::default()
    };
    let mut failures = Vec::new();
    // The daemon removes its own socket when it stops; count that removal.
    let socket_present = paths.socket.exists();
    remove_login_service(&paths, &mut outcome, &mut failures);
    let desktop_removed = remove_desktop_login_item(&paths, &mut failures);
    let stopped = match daemon::stop(&paths) {
        Ok(stopped) => {
            outcome.daemon_stopped = stopped == daemon::Stopped::Stopped;
            true
        }
        Err(message) => {
            failures.push(message);
            false
        }
    };
    remove_adapters(&mut outcome, &mut failures);
    if stopped && !daemon::answers(&paths.socket) {
        remove_ipc(&paths, &mut outcome, &mut failures);
        outcome.socket_removed |= socket_present && !paths.socket.exists();
        remove_files(&paths, &mut outcome, &mut failures);
    } else if stopped {
        failures.push(format!(
            "SETUP_DAEMON_STILL_ANSWERS\nA daemon still answers at {}; its socket and the ARC database were kept. Stop it with SIGTERM, then re-run arcctl setup uninstall --yes.",
            paths.socket.display()
        ));
    }
    if keep_history {
        let bytes = diagnostic::render(&status, &outcome);
        if let Err(error) = files::write_atomic(&paths.diagnostic(), &bytes, 0o600) {
            failures.push(format!(
                "SETUP_DIAGNOSTIC_FAILED\nCannot write the uninstall diagnostic {} ({error}).",
                paths.diagnostic().display()
            ));
        }
    }
    print!(
        "{}",
        summary(&paths, &outcome, keep_history, desktop_removed)
    );
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{}\nSETUP_UNINSTALL_INCOMPLETE\nRe-run arcctl setup uninstall --yes to finish.",
            failures.join("\n")
        ))
    }
}

fn plan(paths: &SetupPaths) -> String {
    let mut text = String::from("Plan:\n");
    if paths.plist.exists() {
        let _ = writeln!(
            text,
            "  run {} bootout {}, then remove {}",
            paths.launchctl.display(),
            paths.service(),
            paths.plist.display()
        );
    }
    if paths.desktop_plist().exists() {
        let _ = writeln!(
            text,
            "  run {} bootout {}, then remove {}",
            paths.launchctl.display(),
            paths.desktop_service(),
            paths.desktop_plist().display()
        );
    }
    let _ = writeln!(
        text,
        "  stop arc-daemon if it runs; remove {} and {}",
        paths.socket.display(),
        paths.anchor.display()
    );
    let _ = writeln!(
        text,
        "  arcctl plugins uninstall <vendor> --scope user for every installed ARC adapter"
    );
    for path in owned_paths(paths) {
        if path.exists() {
            let _ = writeln!(text, "  remove {}", path.display());
        }
    }
    text
}

fn remove_login_service(paths: &SetupPaths, outcome: &mut Outcome, failures: &mut Vec<String>) {
    if !paths.plist.exists() {
        return;
    }
    match launch_agent::bootout(paths) {
        Ok(()) => match files::remove_file(&paths.plist) {
            Ok(_) => outcome.login_service_removed = true,
            Err(error) => failures.push(format!(
                "SETUP_PLIST_REMOVE_FAILED\nCannot remove {} ({error}).",
                paths.plist.display()
            )),
        },
        // The plist stays, so a re-run boots the service out again.
        Err(refused) => failures.push(format!(
            "SETUP_BOOTOUT_FAILED\n{}; the login service plist {} was kept.",
            refused.sentence(),
            paths.plist.display()
        )),
    }
}

/// The desktop login item, when present: bootout (the open app keeps
/// running), then its plist. Returns whether it was removed.
fn remove_desktop_login_item(paths: &SetupPaths, failures: &mut Vec<String>) -> bool {
    let plist = paths.desktop_plist();
    if !plist.exists() {
        return false;
    }
    match launch_agent::bootout_desktop(paths) {
        Ok(()) => match files::remove_file(&plist) {
            Ok(_) => true,
            Err(error) => {
                failures.push(format!(
                    "SETUP_PLIST_REMOVE_FAILED\nCannot remove {} ({error}).",
                    plist.display()
                ));
                false
            }
        },
        Err(refused) => {
            failures.push(format!(
                "SETUP_BOOTOUT_FAILED\n{}; the desktop login item plist {} was kept.",
                refused.sentence(),
                plist.display()
            ));
            false
        }
    }
}

/// ARC's hook entries (`arcctl hooks install`) and ARC packages
/// (`arcctl plugins install`) in user scope, each through its own
/// transactional uninstall, which reverts only ARC's edits.
fn remove_adapters(outcome: &mut Outcome, failures: &mut Vec<String>) {
    for vendor in Vendor::ALL {
        let adapter = vendor.adapter();
        let installed = adapter
            .hook_settings(Scope::User, None)
            .is_some_and(|settings| {
                matches!(adapter.scan_hook(&settings), HookScan::Installed { .. })
            });
        if !installed {
            continue;
        }
        let command = HooksCommand::Uninstall {
            vendor,
            scope: Scope::User,
            workspace: None,
        };
        record(vendor.id(), crate::hooks::run(command), outcome, failures);
    }
    for vendor in crate::plugins::user_scope_vendors() {
        // The package uninstall (and, for a hook-only vendor, its hook
        // route, which also clears ARC's unused lock sidecars) reports an
        // absent install on stderr and succeeds; that vendor had nothing to
        // remove and is not listed.
        let (code, text) = capture_stderr(|| crate::plugins::uninstall_user_scope(vendor, false));
        if text.starts_with("No ARC package for ") && code == ExitCode::SUCCESS {
            continue;
        }
        eprint!("{text}");
        record(vendor, code, outcome, failures);
    }
}

/// Run `call` with this process's stderr redirected into an unlinked
/// temporary file, then return its result and what it wrote. A file, not
/// a pipe, so a long message can never block the call.
fn capture_stderr(call: impl FnOnce() -> ExitCode) -> (ExitCode, String) {
    use std::{
        io::{Read, Seek, Write},
        os::fd::AsRawFd,
    };
    let path = std::env::temp_dir().join(format!(".arc-setup-{}.stderr", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path);
    let _ = std::fs::remove_file(&path);
    let Ok(mut file) = file else {
        return (call(), String::new());
    };
    let _ = std::io::stderr().flush();
    // SAFETY: dup/dup2 only duplicate descriptors this process owns.
    let saved = unsafe { libc::dup(libc::STDERR_FILENO) };
    if saved < 0 || unsafe { libc::dup2(file.as_raw_fd(), libc::STDERR_FILENO) } < 0 {
        return (call(), String::new());
    }
    let code = call();
    let _ = std::io::stderr().flush();
    // SAFETY: restores the saved descriptor and closes the duplicate.
    unsafe {
        libc::dup2(saved, libc::STDERR_FILENO);
        libc::close(saved);
    }
    let mut text = String::new();
    let _ = file.rewind();
    let _ = file.read_to_string(&mut text);
    (code, text)
}

fn record(vendor: VendorId, code: ExitCode, outcome: &mut Outcome, failures: &mut Vec<String>) {
    if code == ExitCode::SUCCESS {
        let id = diagnostic::vendor_id(vendor);
        if !outcome.adapters_removed.contains(&id) {
            outcome.adapters_removed.push(id);
        }
    } else {
        failures.push(format!(
            "SETUP_ADAPTER_UNINSTALL_FAILED\nThe {} adapter rollback failed; its previous settings are kept. Retry with arcctl setup uninstall --yes.",
            vendor.as_str()
        ));
    }
}

fn remove_ipc(paths: &SetupPaths, outcome: &mut Outcome, failures: &mut Vec<String>) {
    let socket = if paths.default_socket {
        // `<runtime root>/arc` holds only ARC's socket and its sidecars.
        paths.socket.parent().map(PathBuf::from)
    } else {
        Some(paths.socket.clone())
    };
    if let Some(socket) = socket {
        match files::remove_tree(&socket) {
            Ok(removed) => outcome.socket_removed = removed,
            Err(error) => failures.push(format!(
                "SETUP_SOCKET_REMOVE_FAILED\nCannot remove {} ({error}).",
                socket.display()
            )),
        }
    }
    match daemon::remove_anchor(&paths.anchor) {
        Ok(removed) => outcome.anchor_removed = removed,
        Err(error) => failures.push(format!(
            "SETUP_ANCHOR_REMOVE_FAILED\nCannot remove {} ({error}).",
            paths.anchor.display()
        )),
    }
}

/// ARC's own files: the prefix, and the database directory when it is
/// ARC's default one; beside an overridden database, only the database
/// files, the setup state and ARC's own sidecar entries.
fn owned_paths(paths: &SetupPaths) -> Vec<PathBuf> {
    let mut owned = vec![paths.prefix.clone()];
    if paths.default_database {
        owned.push(paths.data_dir().to_path_buf());
    } else {
        owned.extend(paths.database_files());
        owned.push(paths.state.clone());
        owned.extend(DATA_ENTRIES.iter().map(|name| paths.data_dir().join(name)));
        // The database's own sidecars: `.<database file name>.*`.
        if let Some(name) = paths.database.file_name().and_then(|n| n.to_str()) {
            let prefix = format!(".{name}.");
            owned.extend(entries(paths.data_dir(), |entry| {
                entry.starts_with(&prefix)
            }));
        }
    }
    if !paths.default_socket {
        if let Some(dir) = paths.socket.parent() {
            owned.extend(entries(dir, |entry| {
                SOCKET_SIDECARS
                    .iter()
                    .any(|prefix| entry.starts_with(prefix))
            }));
        }
    }
    owned
}

/// The entries of `dir` whose UTF-8 name matches, sorted.
fn entries(dir: &std::path::Path, matches: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(&matches))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

fn remove_files(paths: &SetupPaths, outcome: &mut Outcome, failures: &mut Vec<String>) {
    for path in owned_paths(paths) {
        match files::remove_tree(&path) {
            Ok(true) => outcome.arc_files_removed += 1,
            Ok(false) => {}
            Err(error) => failures.push(format!(
                "SETUP_FILE_REMOVE_FAILED\nCannot remove {} ({error}).",
                path.display()
            )),
        }
    }
    // `Application Support/arc` once its `bin` is gone and nothing else is.
    if let Some(parent) = paths.prefix.parent() {
        files::remove_empty_dir(parent);
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

fn summary(paths: &SetupPaths, outcome: &Outcome, keep_history: bool, desktop: bool) -> String {
    let nothing = !desktop
        && !outcome.login_service_removed
        && !outcome.daemon_stopped
        && !outcome.socket_removed
        && !outcome.anchor_removed
        && outcome.adapters_removed.is_empty()
        && outcome.arc_files_removed == 0;
    let mut text = if nothing {
        String::from("Nothing to remove: ARC is not installed for this account.\n")
    } else {
        String::from("Uninstalled ARC.\n")
    };
    let _ = writeln!(text, "Removed:");
    let _ = writeln!(
        text,
        "  Login service: {}",
        yes_no(outcome.login_service_removed)
    );
    if desktop {
        let _ = writeln!(text, "  Desktop login item: yes");
    }
    let _ = writeln!(text, "  Daemon stopped: {}", yes_no(outcome.daemon_stopped));
    let _ = writeln!(
        text,
        "  IPC socket: {}; instance anchor: {}",
        yes_no(outcome.socket_removed),
        yes_no(outcome.anchor_removed)
    );
    let adapters = if outcome.adapters_removed.is_empty() {
        "none".to_owned()
    } else {
        outcome.adapters_removed.join(", ")
    };
    let _ = writeln!(text, "  ARC adapter hooks: {adapters}");
    let _ = writeln!(text, "  ARC files: {}", outcome.arc_files_removed);
    let _ = writeln!(text, "Kept:");
    let _ = writeln!(
        text,
        "  Running managed jobs left running: {}",
        outcome.managed_jobs_left_running
    );
    let _ = writeln!(text, "  Diagnostic kept: {}", yes_no(keep_history));
    if keep_history {
        let _ = writeln!(text, "  Diagnostic: {}", paths.diagnostic().display());
    }
    text
}
