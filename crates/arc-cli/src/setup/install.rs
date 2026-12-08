//! `arcctl setup install` (SRS §7.1 items 2-6, DEC-023, R-019).
//!
//! Order: verify a supplied release manifest (refused before anything is
//! printed or written); the notice and the approval; copy `arcctl` and
//! `arc-daemon` (and a supplied `arc-desktop` bundle) from beside the
//! running arcctl into the user-scope prefix; initialize the database and
//! protocol version; write the LaunchAgent and `bootstrap gui/<uid>` it;
//! install the selected adapters through `arcctl plugins install`; record
//! the mode in the setup state file; print the summary. With
//! `--desktop-app <APP>`, the desktop login item `dev.arc.desktop` is
//! written after the login service (switch catalogue Lane B).
use super::{
    daemon, files, full, launch_agent, least_privilege, notice,
    notice::Approval,
    paths::{SetupPaths, BINARIES},
    reason_sentence, reduced_sentence,
};
use arc_ipc::{
    plugins::VendorId,
    setup::{LeastPrivilegeReason, SetupStatus},
};
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    process::ExitCode,
};

pub(super) struct Request {
    pub(super) yes: bool,
    pub(super) dry_run: bool,
    pub(super) no_login_service: bool,
    pub(super) manifest: Option<PathBuf>,
    pub(super) trusted_key: Option<PathBuf>,
    pub(super) vendors: Vec<VendorId>,
    pub(super) bundle: Option<PathBuf>,
    pub(super) desktop_app: Option<PathBuf>,
}

pub(super) fn run(request: &Request) -> Result<(), String> {
    let paths = SetupPaths::resolve()?;
    if let Some(manifest) = &request.manifest {
        verify(manifest, request.trusted_key.as_deref())?;
    }
    let sources = sources(request)?;
    let desktop = desktop_app(request)?;
    let notice = notice::install(
        !request.no_login_service,
        &request.vendors,
        desktop.as_deref(),
    );
    if request.dry_run {
        print!("{notice}{}", plan(&paths, request, &sources));
        println!("Dry run: nothing was written.");
        return Ok(());
    }
    if notice::confirm(&notice, request.yes, "install")? == Approval::Declined {
        return Err("SETUP_CANCELLED\nInstall was not approved. Nothing was written.".into());
    }
    install(&paths, request, &sources)
}

/// `setup install --manifest`: the frozen release check, before any write.
fn verify(manifest: &Path, trusted_key: Option<&Path>) -> Result<(), String> {
    let dir = manifest
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    match crate::release::verify_api::verify_release(dir, manifest, trusted_key) {
        Ok(release) => {
            println!(
                "Release verified: version {}, protocol major {}, {} files.",
                release.version, release.protocol_major, release.files
            );
            Ok(())
        }
        Err(refusal) => Err(format!(
            "SETUP_RELEASE_REFUSED\nThe release did not verify ({}: {}). {} Nothing was written.",
            refusal.reason.as_str(),
            refusal.path,
            refusal.detail
        )),
    }
}

/// `--desktop-app`: an absolute path to an existing app directory.
fn desktop_app(request: &Request) -> Result<Option<PathBuf>, String> {
    match &request.desktop_app {
        None => Ok(None),
        Some(app) if app.is_absolute() && app.is_dir() => Ok(Some(app.clone())),
        Some(app) => Err(format!(
            "SETUP_DESKTOP_APP_INVALID\n--desktop-app {} must be the absolute path of the installed desktop app (a directory such as /Applications/ARC.app). Nothing was written.",
            app.display()
        )),
    }
}

/// The files the install copies: each binary beside the running arcctl,
/// and the bundle when supplied.
struct Sources {
    binaries: Vec<(PathBuf, &'static str)>,
    bundle: Option<(PathBuf, PathBuf)>,
}

fn sources(request: &Request) -> Result<Sources, String> {
    let exe = std::env::current_exe().map_err(|error| {
        format!("SETUP_SOURCE_MISSING\nCannot locate this arcctl ({error}). Run the arcctl shipped with arc-daemon.")
    })?;
    let dir = exe.parent().unwrap_or(Path::new("/"));
    let mut binaries = Vec::new();
    for name in BINARIES {
        let source = if name == "arcctl" {
            exe.clone()
        } else {
            dir.join(name)
        };
        if !source.is_file() {
            return Err(format!(
                "SETUP_SOURCE_MISSING\n{} is missing; run the arcctl shipped beside arc-daemon. Nothing was written.",
                source.display()
            ));
        }
        binaries.push((source, name));
    }
    let bundle = match &request.bundle {
        None => None,
        Some(bundle) if bundle.is_dir() => {
            let name = bundle.file_name().ok_or_else(|| {
                "SETUP_BUNDLE_INVALID\n--bundle must name a directory such as ARC.app.".to_owned()
            })?;
            Some((bundle.clone(), PathBuf::from(name)))
        }
        Some(bundle) => {
            return Err(format!(
                "SETUP_BUNDLE_INVALID\n--bundle {} is not a directory; pass the arc-desktop bundle directory. Nothing was written.",
                bundle.display()
            ))
        }
    };
    Ok(Sources { binaries, bundle })
}

fn plan(paths: &SetupPaths, request: &Request, sources: &Sources) -> String {
    let mut text = String::from("Plan:\n");
    for (_, name) in &sources.binaries {
        let _ = writeln!(text, "  copy {}", paths.prefix.join(name).display());
    }
    if let Some((_, name)) = &sources.bundle {
        let _ = writeln!(text, "  copy {}", paths.prefix.join(name).display());
    }
    let _ = writeln!(
        text,
        "  initialize the ARC database {} (protocol 1)",
        paths.database.display()
    );
    if request.no_login_service {
        let _ = writeln!(text, "  no login service (least_privilege)");
    } else {
        let _ = writeln!(text, "  write {}", paths.plist.display());
        let _ = writeln!(
            text,
            "  run {} bootstrap {} {}",
            paths.launchctl.display(),
            paths.domain(),
            paths.plist.display()
        );
    }
    if request.desktop_app.is_some() {
        let _ = writeln!(text, "  write {}", paths.desktop_plist().display());
    }
    for vendor in &request.vendors {
        let _ = writeln!(
            text,
            "  arcctl plugins install {} --scope user",
            vendor.as_str()
        );
    }
    let _ = writeln!(text, "  record the setup state {}", paths.state.display());
    text
}

fn write_failed(what: &Path, error: std::io::Error) -> String {
    format!(
        "SETUP_WRITE_FAILED\nCannot write {} ({error}). Fix its permissions and re-run arcctl setup install --yes; arcctl setup uninstall removes what was written.",
        what.display()
    )
}

fn install(paths: &SetupPaths, request: &Request, sources: &Sources) -> Result<(), String> {
    for (source, name) in &sources.binaries {
        let target = paths.prefix.join(name);
        files::copy_executable(source, &target).map_err(|e| write_failed(&target, e))?;
    }
    if let Some((source, name)) = &sources.bundle {
        let target = paths.prefix.join(name);
        files::copy_tree(source, &target).map_err(|e| write_failed(&target, e))?;
    }
    let schema = daemon::initialize(paths)?;
    let (status, service) = login_service(paths, request.no_login_service)?;
    if let Some(app) = &request.desktop_app {
        let plist = launch_agent::desktop_plist(app);
        let target = paths.desktop_plist();
        files::write_atomic(&target, plist.as_bytes(), 0o644)
            .map_err(|e| write_failed(&target, e))?;
    }
    let mut adapter_failures = Vec::new();
    for vendor in &request.vendors {
        if crate::plugins::install_user_scope(*vendor, false) != ExitCode::SUCCESS {
            adapter_failures.push(vendor.as_str());
        }
    }
    let bytes = serde_json::to_vec(&status).map_err(|_| "LOCAL_PREPARATION_FAILED")?;
    files::write_atomic(&paths.state, &bytes, 0o600).map_err(|e| write_failed(&paths.state, e))?;
    print!(
        "{}",
        summary(paths, request, sources, schema, &status, &service)
    );
    if adapter_failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "SETUP_ADAPTER_FAILED\nARC is installed, but the adapter install failed for: {}. Retry with arcctl plugins install <vendor> --scope user.",
            adapter_failures.join(", ")
        ))
    }
}

/// Register the login service, or record why ARC runs without it.
fn login_service(paths: &SetupPaths, skip: bool) -> Result<(SetupStatus, String), String> {
    if skip {
        return Ok((
            least_privilege(LeastPrivilegeReason::Flag),
            "not registered".into(),
        ));
    }
    if paths.plist.exists() {
        // A reinstall replaces the loaded service; one not loaded is fine.
        let _ = launch_agent::bootout(paths);
    }
    let plist = launch_agent::plist(paths);
    files::write_atomic(&paths.plist, plist.as_bytes(), 0o644)
        .map_err(|e| write_failed(&paths.plist, e))?;
    match launch_agent::bootstrap(paths, &paths.plist) {
        Ok(()) => Ok((
            full(),
            format!(
                "{} (launchctl bootstrap {})",
                paths.plist.display(),
                paths.domain()
            ),
        )),
        Err(refused) => {
            // No dangling LaunchAgent: a refused plist would load at the
            // next login without the user's working approval.
            files::remove_file(&paths.plist).map_err(|e| write_failed(&paths.plist, e))?;
            Ok((
                least_privilege(LeastPrivilegeReason::LaunchctlRefused),
                format!("not registered; {}", refused.sentence()),
            ))
        }
    }
}

fn summary(
    paths: &SetupPaths,
    request: &Request,
    sources: &Sources,
    schema: u32,
    status: &SetupStatus,
    service: &str,
) -> String {
    let mode = if status.reason.is_some() {
        "least_privilege"
    } else {
        "full"
    };
    let mut names: Vec<String> = sources
        .binaries
        .iter()
        .map(|(_, n)| (*n).to_owned())
        .collect();
    if let Some((_, name)) = &sources.bundle {
        names.push(name.display().to_string());
    }
    let adapters: Vec<_> = request.vendors.iter().map(|v| v.as_str()).collect();
    let mut text = format!("Installed ARC ({mode} mode).\n");
    let _ = writeln!(
        text,
        "  Binaries: {} ({})",
        paths.prefix.display(),
        names.join(", ")
    );
    let _ = writeln!(text, "  Login service: {service}");
    if request.desktop_app.is_some() {
        let _ = writeln!(
            text,
            "  Desktop login item: {} (opens at your next login)",
            paths.desktop_plist().display()
        );
    }
    let _ = writeln!(
        text,
        "  Database: {} (schema {schema}, protocol 1)",
        paths.database.display()
    );
    let _ = writeln!(
        text,
        "  Adapters: {}",
        if adapters.is_empty() {
            "none".to_owned()
        } else {
            adapters.join(", ")
        }
    );
    if let Some(reason) = status.reason {
        let _ = writeln!(text, "least_privilege: {}.", reason_sentence(reason));
        for capability in &status.reduced {
            let _ = writeln!(text, "  Reduced: {}.", reduced_sentence(*capability));
        }
        if let Some(command) = &status.recovery_command {
            let _ = writeln!(text, "  Recover full mode: {command}");
        }
    }
    let _ = writeln!(text, "Status: arcctl setup status");
    let _ = writeln!(text, "Undo: arcctl setup uninstall");
    text
}
