//! The resident daemon as `arcctl setup` sees it (SRS §7.1 item 5, §7.4):
//!
//! - [`initialize`]: the database and protocol version exist once a daemon
//!   answers `daemon.hello` with protocol 1 and `diagnostics.doctor` with a
//!   verified schema. When none answers, the installed `arc-daemon` is
//!   started once (it migrates the database), checked, and stopped again
//!   with SIGTERM; the login service starts its own instance later.
//! - [`stop`]: the daemon holding ARC's instance anchor is identified by the
//!   pid and start time it recorded there and stopped with SIGTERM, the
//!   daemon's documented stop. Never a managed job: a job is not the anchor
//!   owner, and ARC never signals one during uninstall.
//! - [`managed_jobs`]: the processes an `arcctl` wrapper is running now,
//!   counted read-only for the uninstall summary.
use super::paths::SetupPaths;
use arc_ipc::{DoctorReport, OPERATION_DOCTOR, OPERATION_HELLO, PROTOCOL_VERSION, STATUS_OK};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// How long a daemon may take to start answering or to stop.
const DEADLINE: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(25);

/// The database's verified schema version, from a daemon that answers.
fn schema(socket: &Path) -> Option<u32> {
    let hello = crate::request(socket, OPERATION_HELLO).ok()?;
    if hello.status != STATUS_OK || hello.protocol_version != PROTOCOL_VERSION {
        return None;
    }
    let doctor = crate::request(socket, OPERATION_DOCTOR).ok()?;
    if doctor.status != STATUS_OK {
        return None;
    }
    let report: DoctorReport = serde_json::from_value(doctor.result?).ok()?;
    if report.validation_error().is_some() {
        return None;
    }
    report.schema.map(|schema| schema.supported_version)
}

/// Whether a daemon answers `daemon.hello` on `socket`.
pub(super) fn answers(socket: &Path) -> bool {
    crate::request(socket, OPERATION_HELLO).is_ok()
}

/// Ensure the ARC database and protocol version exist; returns the schema
/// version.
pub(super) fn initialize(paths: &SetupPaths) -> Result<u32, String> {
    if let Some(version) = schema(&paths.socket) {
        return Ok(version);
    }
    let failed = |detail: String| {
        format!(
            "SETUP_DATABASE_INIT_FAILED\n{detail} Check that {} runs, then re-run arcctl setup install --yes.",
            paths.daemon().display()
        )
    };
    let mut child = Command::new(paths.daemon())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| failed(format!("Cannot start the installed arc-daemon ({error}).")))?;
    let started = Instant::now();
    let version = loop {
        if let Some(version) = schema(&paths.socket) {
            break Ok(version);
        }
        if let Ok(Some(status)) = child.try_wait() {
            break Err(failed(format!(
                "The installed arc-daemon exited ({status}) before answering."
            )));
        }
        if started.elapsed() > DEADLINE {
            break Err(failed(
                "The installed arc-daemon did not answer within 30 s.".to_owned(),
            ));
        }
        std::thread::sleep(POLL);
    };
    if child.try_wait().ok().flatten().is_none() {
        // SAFETY: the pid is this process's own unreaped child.
        unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) };
        let _ = child.wait();
    }
    version
}

/// The anchor owner's recorded pid and start time.
fn owner(file: &mut File) -> Option<(u32, u64)> {
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    let field = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|value| value.parse::<u64>().ok())
    };
    Some((u32::try_from(field("pid=")?).ok()?, field("start_time=")?))
}

fn open_anchor(anchor: &Path) -> io::Result<Option<File>> {
    match OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(anchor)
    {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether a live daemon still holds the anchor's lock.
fn held(anchor: &Path) -> io::Result<bool> {
    let Some(file) = open_anchor(anchor)? else {
        return Ok(false);
    };
    match file.try_lock() {
        Ok(()) => Ok(false),
        Err(fs::TryLockError::WouldBlock) => Ok(true),
        Err(fs::TryLockError::Error(error)) => Err(error),
    }
}

/// The process start time in microseconds, as the daemon records it.
fn start_time(pid: u32) -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: proc_pidinfo writes at most `size` bytes into `info`.
        let written = unsafe {
            libc::proc_pidinfo(
                pid as libc::c_int,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            )
        };
        (written == size).then(|| info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
    }
    #[cfg(not(target_os = "macos"))]
    {
        arc_core::process_identity::process_start_time(pid).ok()
    }
}

/// Whether a daemon was running and has now stopped.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Stopped {
    NotRunning,
    Stopped,
}

/// Stop the daemon holding the instance anchor, after its identity check.
pub(super) fn stop(paths: &SetupPaths) -> Result<Stopped, String> {
    let unreadable = |error: io::Error| {
        format!(
            "SETUP_DAEMON_STOP_FAILED\nCannot read the ARC instance anchor {} ({error}). Stop arc-daemon with SIGTERM, then re-run arcctl setup uninstall --yes.",
            paths.anchor.display()
        )
    };
    if !held(&paths.anchor).map_err(unreadable)? {
        return Ok(Stopped::NotRunning);
    }
    let mut file = open_anchor(&paths.anchor)
        .map_err(unreadable)?
        .ok_or_else(|| unreadable(io::ErrorKind::NotFound.into()))?;
    let unverified = || {
        format!(
            "SETUP_DAEMON_STOP_FAILED\nThe ARC instance anchor {} is held by a process ARC cannot verify. Stop arc-daemon with SIGTERM, then re-run arcctl setup uninstall --yes.",
            paths.anchor.display()
        )
    };
    let (pid, recorded) = owner(&mut file).ok_or_else(unverified)?;
    if pid == 0 || pid > i32::MAX as u32 || start_time(pid) != Some(recorded) {
        return Err(unverified());
    }
    // SAFETY: the pid's start time matches the anchor owner's record.
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    let started = Instant::now();
    while held(&paths.anchor).map_err(unreadable)? {
        if started.elapsed() > DEADLINE {
            return Err(format!(
                "SETUP_DAEMON_STOP_FAILED\narc-daemon (pid {pid}) did not stop within 30 s of SIGTERM. Re-run arcctl setup uninstall --yes once it has stopped."
            ));
        }
        std::thread::sleep(POLL);
    }
    Ok(Stopped::Stopped)
}

/// Remove the instance anchor when no daemon holds it, and its directory
/// when that is then empty. Returns whether the anchor was removed.
pub(super) fn remove_anchor(anchor: &Path) -> io::Result<bool> {
    let Some(file) = open_anchor(anchor)? else {
        return Ok(false);
    };
    match file.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            return Err(io::Error::other("a running daemon holds it"))
        }
        Err(fs::TryLockError::Error(error)) => return Err(error),
    }
    // Unlinked while this process holds the lock, so no daemon acquires
    // the inode being removed.
    fs::remove_file(anchor)?;
    drop(file);
    if let Some(dir) = anchor.parent() {
        let _ = fs::remove_dir(dir);
    }
    Ok(true)
}

/// The processes an `arcctl` wrapper (exec, hook-exec, launch) runs now,
/// other than this command's own; read-only.
pub(super) fn managed_jobs() -> usize {
    let scan = arc_platform::process_scan::scan();
    let names: HashMap<u32, &str> = scan
        .processes
        .iter()
        .map(|process| (process.identity.pid, process.name.as_str()))
        .collect();
    let me = std::process::id();
    scan.processes
        .iter()
        .filter(|process| process.parent_pid != me)
        .filter(|process| names.get(&process.parent_pid) == Some(&"arcctl"))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_owner_parse_and_unheld_anchor_removal() {
        let root = std::env::temp_dir().join(format!("arc-setup-anchor-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("arc-instance-1");
        fs::create_dir_all(&dir).unwrap();
        let anchor = dir.join("daemon.lock");
        assert!(!held(&anchor).unwrap());
        assert!(!remove_anchor(&anchor).unwrap());
        fs::write(&anchor, "pid=42\nstart_time=7\n").unwrap();
        let mut file = File::open(&anchor).unwrap();
        assert_eq!(owner(&mut file), Some((42, 7)));
        // A held anchor (a live daemon) is covered by the setup_lifecycle
        // target with a real daemon; a lock held here could be inherited by
        // a sibling test's forked child.
        assert!(!held(&anchor).unwrap());
        assert!(remove_anchor(&anchor).unwrap());
        assert!(!dir.exists());
        assert!(start_time(std::process::id()).is_some());
        fs::remove_dir_all(&root).unwrap();
    }
}
