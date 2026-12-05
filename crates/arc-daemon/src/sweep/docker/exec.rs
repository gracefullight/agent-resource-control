//! One bounded call of the configured docker executable (Lane B).
//!
//! The executable is the absolute path the daemon was configured with; it is
//! never looked up on PATH. Each call runs off the async runtime in its own
//! process group with no standard input, bounded output and a timeout; the
//! group is killed when the call ends, so no descendant outlives it. The
//! environment is cleared except for the variables the Docker CLI needs to
//! find its configuration and the selected engine.
use crate::sweep::start_guard::{self, Point};
use std::{
    io::Read,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// Largest stdout read (an inspect of every image or container).
const MAX_STDOUT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_STDERR_BYTES: u64 = 8 * 1024;
const POLL: Duration = Duration::from_millis(5);
const OUTPUT_GRACE: Duration = Duration::from_millis(500);
/// Variables forwarded from the daemon's own environment.
const FORWARDED: [&str; 9] = [
    "HOME",
    "PATH",
    "TMPDIR",
    "DOCKER_HOST",
    "DOCKER_CONTEXT",
    "DOCKER_CONFIG",
    "DOCKER_CERT_PATH",
    "DOCKER_TLS_VERIFY",
    "DOCKER_API_VERSION",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Output {
    pub(crate) success: bool,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: String,
}
impl Output {
    pub(crate) fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
    /// The engine refused the socket for lack of permission.
    pub(crate) fn permission_denied(&self) -> bool {
        self.stderr
            .to_ascii_lowercase()
            .contains("permission denied")
    }
    /// The object named by the call does not exist.
    pub(crate) fn no_such_object(&self) -> bool {
        self.stderr.to_ascii_lowercase().contains("no such")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExecError {
    /// The configured path is missing or not executable.
    NotFound,
    TimedOut,
    Failed,
}

/// Run `executable args...` and collect its output.
pub(crate) async fn run(
    executable: &Path,
    args: Vec<String>,
    timeout: Duration,
) -> Result<Output, ExecError> {
    let executable = executable.to_path_buf();
    tokio::task::spawn_blocking(move || run_blocking(&executable, &args, timeout, None))
        .await
        .map_err(|_| ExecError::Failed)?
        .unwrap_or(Err(ExecError::Failed))
}

/// [`run`] for a destructive call (`rm`, `rmi`, `volume rm`, `builder
/// prune`). The spawn holds a start permit (SAFE-013); `None` means the
/// committed Governor master switch is OFF and nothing was spawned. The
/// fixture start barrier at `point` is observed before the permit.
pub(crate) async fn run_destructive(
    executable: &Path,
    args: Vec<String>,
    timeout: Duration,
    point: Point,
) -> Option<Result<Output, ExecError>> {
    let executable = executable.to_path_buf();
    tokio::task::spawn_blocking(move || run_blocking(&executable, &args, timeout, Some(point)))
        .await
        .unwrap_or(Some(Err(ExecError::Failed)))
}

fn reader(pipe: Option<impl Read + Send + 'static>, limit: u64) -> mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = pipe {
            let _ = pipe.take(limit).read_to_end(&mut bytes);
        }
        let _ = sender.send(bytes);
    });
    receiver
}

fn run_blocking(
    executable: &PathBuf,
    args: &[String],
    timeout: Duration,
    destructive: Option<Point>,
) -> Option<Result<Output, ExecError>> {
    if !executable.is_absolute() || !executable.is_file() {
        return Some(Err(ExecError::NotFound));
    }
    if let Some(point) = destructive {
        if start_guard::wait_blocking(point).is_err() {
            return Some(Err(ExecError::Failed));
        }
    }
    let deadline = Instant::now() + timeout;
    let mut command = Command::new(executable);
    command
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .current_dir("/")
        .process_group(0);
    for name in FORWARDED {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    // Only the spawn itself is ordered against a switch commit; the call's
    // completion and output are collected after the permit is released.
    let permit = match destructive {
        Some(_) => Some(start_guard::begin()?),
        None => None,
    };
    super::count_spawn();
    let spawned = command.spawn().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => ExecError::NotFound,
        _ => ExecError::Failed,
    });
    drop(permit);
    Some(collect(spawned, deadline))
}

fn collect(
    spawned: Result<std::process::Child, ExecError>,
    deadline: Instant,
) -> Result<Output, ExecError> {
    let mut child = spawned?;
    let pid = child.id();
    let stdout = reader(child.stdout.take(), MAX_STDOUT_BYTES);
    let stderr = reader(child.stderr.take(), MAX_STDERR_BYTES);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => break None,
            Ok(None) => thread::sleep(POLL),
            Err(_) => break None,
        }
    };
    kill_group(pid);
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(ExecError::TimedOut);
    };
    let grace = deadline
        .saturating_duration_since(Instant::now())
        .max(OUTPUT_GRACE);
    let stdout = stdout
        .recv_timeout(grace)
        .map_err(|_| ExecError::TimedOut)?;
    let stderr = stderr.recv_timeout(OUTPUT_GRACE).unwrap_or_default();
    Ok(Output {
        success: status.success(),
        stdout,
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

fn kill_group(pid: u32) {
    if let Ok(group) = i32::try_from(pid) {
        // SAFETY: a negative PID addresses only the call's own process group,
        // created by `process_group(0)` with the call as its leader.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
}
