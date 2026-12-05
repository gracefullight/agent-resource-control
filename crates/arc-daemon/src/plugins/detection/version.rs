//! The documented version query, run only on the resolved executable of the
//! explicit PATH, with a cleared environment (that PATH and HOME only), no
//! standard input and a timeout. The query runs in its own process group;
//! the group is killed after the query ends or times out, so no descendant
//! outlives it. The daemon reaps the query itself through the PID-only
//! `arc_platform::child_wait` boundary.
use super::super::Context;
use arc_ipc::plugins::UnavailableReason;
use arc_platform::child_wait::{wait_owned_child, WaitMode};
use std::{
    io::Read,
    os::unix::process::{CommandExt, ExitStatusExt},
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// Largest version-query output read.
const MAX_OUTPUT_BYTES: u64 = 4096;
/// Longest accepted version text.
const MAX_VERSION_BYTES: usize = 64;
const POLL: Duration = Duration::from_millis(5);
/// Time left for the output pipe to close once the query has ended.
const OUTPUT_GRACE: Duration = Duration::from_millis(200);

pub(super) fn query(
    executable: &Path,
    args: &[&str],
    context: &Context,
) -> Result<String, UnavailableReason> {
    let deadline = Instant::now() + context.version_query_timeout;
    let mut command = Command::new(executable);
    command
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .current_dir(context.home.as_deref().unwrap_or(Path::new("/")))
        .process_group(0);
    if let Some(path) = &context.path {
        command.env("PATH", path);
    }
    if let Some(home) = &context.home {
        command.env("HOME", home);
    }
    let mut child = command
        .spawn()
        .map_err(|_| UnavailableReason::VersionQueryFailed)?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let (sender, output) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(stdout) = stdout {
            let _ = stdout.take(MAX_OUTPUT_BYTES).read_to_end(&mut bytes);
        }
        let _ = sender.send(bytes);
    });
    let status = wait_until(pid, deadline);
    // The group outlives a leader that left descendants behind; none may.
    kill_group(pid);
    let status = match status {
        Waited::Exited(status) => status,
        Waited::TimedOut => {
            let _ = wait_terminal(pid);
            return Err(UnavailableReason::Timeout);
        }
        Waited::Lost => return Err(UnavailableReason::VersionQueryFailed),
    };
    let grace = deadline
        .saturating_duration_since(Instant::now())
        .max(OUTPUT_GRACE);
    let bytes = output
        .recv_timeout(grace)
        .map_err(|_| UnavailableReason::Timeout)?;
    if !status.success() {
        return Err(UnavailableReason::VersionQueryFailed);
    }
    parse(&bytes).ok_or(UnavailableReason::VersionQueryFailed)
}

enum Waited {
    Exited(ExitStatus),
    TimedOut,
    /// The child could not be waited for; it is no longer ours to observe.
    Lost,
}

fn terminal(status: &ExitStatus) -> bool {
    status.code().is_some() || status.signal().is_some()
}

fn wait_until(pid: u32, deadline: Instant) -> Waited {
    loop {
        match wait_owned_child(pid, WaitMode::Poll) {
            Ok(Some(event)) if terminal(&event.status) => return Waited::Exited(event.status),
            Ok(Some(_)) => {}
            Ok(None) if Instant::now() >= deadline => return Waited::TimedOut,
            Ok(None) => thread::sleep(POLL),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Waited::Lost,
        }
    }
}

fn wait_terminal(pid: u32) -> std::io::Result<()> {
    loop {
        match wait_owned_child(pid, WaitMode::Blocking) {
            Ok(Some(event)) if terminal(&event.status) => return Ok(()),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

fn kill_group(pid: u32) {
    if let Ok(group) = i32::try_from(pid) {
        // SAFETY: a negative PID addresses only the query's own process group,
        // created by `process_group(0)` with the query as its leader.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
}

/// The first version-shaped token of the output, e.g. `2.1.327` from
/// `2.1.327 (Claude Code)` or `2026.11.13-eacade1` from
/// `cursor-agent 2026.11.13-eacade1`.
pub(super) fn parse(output: &[u8]) -> Option<String> {
    String::from_utf8_lossy(output)
        .split_whitespace()
        .find_map(token)
}

/// One version token: a digit first, at least one `.`, then only
/// alphanumerics and `.-+_`; a leading `v` and surrounding punctuation are
/// dropped.
pub(super) fn token(raw: &str) -> Option<String> {
    let trimmed = raw.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | ',' | ';' | '"' | '\''));
    let text = trimmed
        .strip_prefix(['v', 'V'])
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(trimmed);
    (text.starts_with(|c: char| c.is_ascii_digit())
        && text.contains('.')
        && text.len() <= MAX_VERSION_BYTES
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_')))
    .then(|| text.to_owned())
}
