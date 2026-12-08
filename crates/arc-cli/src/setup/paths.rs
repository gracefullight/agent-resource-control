//! Every path `arcctl setup` writes or removes, resolved once before the
//! notice. All are user scope: under HOME, beside the ARC database, or the
//! ARC socket and instance anchor. The launchctl executable is explicit
//! configuration (`ARC_LAUNCHCTL`, an absolute path; default
//! `/bin/launchctl`); the domain is always the user's `gui/<uid>`.
use std::{
    env,
    path::{Path, PathBuf},
};

/// The LaunchAgent label, the plist's file stem, and the launchctl
/// configuration: shared with the daemon through `arc_platform::launchctl`.
pub(super) use arc_platform::launchctl::DAEMON_LABEL as LABEL;
/// The redacted uninstall diagnostic kept by `--keep-history`, beside the
/// database.
pub(super) const DIAGNOSTIC_FILE: &str = "uninstall-diagnostic.json";
/// The binaries `setup install` copies from beside the running arcctl.
pub(super) const BINARIES: [&str; 2] = ["arcctl", "arc-daemon"];

#[derive(Debug, Clone)]
pub(super) struct SetupPaths {
    /// The user-scope install prefix: `$HOME/Library/Application Support/arc/bin`.
    pub(super) prefix: PathBuf,
    /// `$HOME/Library/LaunchAgents/dev.arc.daemon.plist`.
    pub(super) plist: PathBuf,
    pub(super) launchctl: PathBuf,
    pub(super) uid: u32,
    pub(super) database: PathBuf,
    /// True when `ARC_DB_PATH` is unset: the database directory is ARC's own.
    pub(super) default_database: bool,
    pub(super) state: PathBuf,
    pub(super) socket: PathBuf,
    /// True when `ARC_SOCKET_PATH` is unset: the socket directory is ARC's own.
    pub(super) default_socket: bool,
    pub(super) anchor: PathBuf,
    /// The overrides the LaunchAgent must carry so the login service uses
    /// the database and socket this install initialized.
    pub(super) environment: Vec<(&'static str, PathBuf)>,
}

impl SetupPaths {
    pub(super) fn resolve() -> Result<Self, String> {
        let home = env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .ok_or("SETUP_HOME_UNSET\nHOME must name this account's absolute home directory.")?;
        let launchctl = arc_platform::launchctl::configured()
            .map_err(|fix| format!("SETUP_LAUNCHCTL_INVALID\n{fix}"))?;
        let unavailable = |what: &str, error: std::io::Error| {
            format!("SETUP_PATH_UNAVAILABLE\nCannot locate the ARC {what} ({error}). Set HOME, or {} and {}.", arc_core::ARC_DB_PATH, arc_core::ARC_SOCKET_PATH)
        };
        let database = arc_core::database_path().map_err(|e| unavailable("database", e))?;
        let state = arc_core::setup_state_path().map_err(|e| unavailable("setup state", e))?;
        let socket = arc_core::socket_path().map_err(|e| unavailable("socket", e))?;
        let anchor = arc_core::instance_anchor().map_err(|e| unavailable("instance anchor", e))?;
        let overridden = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
        let default_database = !overridden(arc_core::ARC_DB_PATH);
        let default_socket = !overridden(arc_core::ARC_SOCKET_PATH);
        let mut environment = Vec::new();
        if !default_database {
            environment.push((arc_core::ARC_DB_PATH, database.clone()));
        }
        if !default_socket {
            environment.push((arc_core::ARC_SOCKET_PATH, socket.clone()));
        }
        // The daemon drives `startup.*` through the same launchctl, so an
        // explicitly configured one is carried into the login service.
        if overridden(arc_platform::launchctl::LAUNCHCTL_VARIABLE) {
            environment.push((
                arc_platform::launchctl::LAUNCHCTL_VARIABLE,
                launchctl.clone(),
            ));
        }
        // SAFETY: geteuid has no preconditions or side effects.
        let uid = unsafe { libc::geteuid() };
        Ok(Self {
            prefix: home.join("Library/Application Support/arc/bin"),
            plist: home.join(format!("Library/LaunchAgents/{LABEL}.plist")),
            launchctl,
            uid,
            database,
            default_database,
            state,
            socket,
            default_socket,
            anchor,
            environment,
        })
    }

    /// `gui/<uid>`, the only launchd domain ARC uses.
    pub(super) fn domain(&self) -> String {
        arc_platform::launchctl::domain(self.uid)
    }

    /// `gui/<uid>/dev.arc.daemon`, ARC's own service target.
    pub(super) fn service(&self) -> String {
        arc_platform::launchctl::service(self.uid, LABEL)
    }

    /// `$HOME/Library/LaunchAgents/dev.arc.desktop.plist`, the desktop
    /// app's login item (`startup.desktop`), beside the daemon's plist.
    pub(super) fn desktop_plist(&self) -> PathBuf {
        self.plist
            .with_file_name(format!("{}.plist", arc_platform::launchctl::DESKTOP_LABEL))
    }

    /// `gui/<uid>/dev.arc.desktop`.
    pub(super) fn desktop_service(&self) -> String {
        arc_platform::launchctl::service(self.uid, arc_platform::launchctl::DESKTOP_LABEL)
    }

    pub(super) fn daemon(&self) -> PathBuf {
        self.prefix.join("arc-daemon")
    }

    /// The database directory (the state file and the diagnostic live there).
    pub(super) fn data_dir(&self) -> &Path {
        self.database.parent().unwrap_or(Path::new("/"))
    }

    pub(super) fn diagnostic(&self) -> PathBuf {
        self.database.with_file_name(DIAGNOSTIC_FILE)
    }

    /// The database's own files: the file, its WAL, shared memory and
    /// rollback journal.
    pub(super) fn database_files(&self) -> Vec<PathBuf> {
        ["", "-wal", "-shm", "-journal"]
            .into_iter()
            .map(|suffix| {
                let mut name = self.database.clone().into_os_string();
                name.push(suffix);
                PathBuf::from(name)
            })
            .collect()
    }
}
