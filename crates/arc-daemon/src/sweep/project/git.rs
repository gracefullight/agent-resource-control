//! Bounded `git` children for the scan: `check-ignore --stdin`, `ls-files`
//! and `rev-parse --git-path`. `git` is resolved on the daemon's PATH and
//! runs with a cleared environment (PATH and HOME only), no stdin unless
//! input is given, and is killed at the pass deadline.
use std::{
    ffi::OsStr,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(5);

pub(crate) fn run(
    repo: &Path,
    args: &[&str],
    input: Option<Vec<u8>>,
    deadline: Instant,
) -> Result<Vec<u8>, &'static str> {
    let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    run_os(repo, &args, input, deadline)
}

/// Run `git -C <repo> <args>`. Exit status 0, and 1 for `check-ignore`
/// (nothing ignored), return stdout; anything else is an error code.
pub(crate) fn run_os(
    repo: &Path,
    args: &[&OsStr],
    input: Option<Vec<u8>>,
    deadline: Instant,
) -> Result<Vec<u8>, &'static str> {
    let mut command = Command::new("git");
    command.env_clear();
    for name in ["PATH", "HOME", "LLVM_PROFILE_FILE"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| "GIT_UNAVAILABLE")?;
    let writer = child.stdin.take().zip(input).map(|(mut stdin, bytes)| {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        })
    });
    let mut stdout = child.stdout.take().ok_or("GIT_UNAVAILABLE")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("GIT_TIMEOUT");
            }
        }
    };
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    let output = reader
        .join()
        .map_err(|_| "GIT_FAILED")?
        .map_err(|_| "GIT_FAILED")?;
    let check_ignore = args.first().is_some_and(|arg| *arg == "check-ignore");
    match status.code() {
        Some(0) => Ok(output),
        Some(1) if check_ignore => Ok(output),
        _ => Err("GIT_FAILED"),
    }
}
