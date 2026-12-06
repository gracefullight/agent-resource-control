//! One run of the bench workload, measured the same way in both arms.
//!
//! The direct child (the workload itself in the OFF arm, built `arcctl exec`
//! in the ON arm) is reaped with `wait4`: its exit code and its rusage, which
//! includes the descendants it reaped (CPU core-seconds through
//! `arc_platform::child_wait::TerminalUsage`, and peak RSS). While it runs,
//! the Meter's `arc_platform::process_tree` reading of the child's tree is
//! sampled for its summed resident size, reported beside the rusage values
//! as a cross-check (none on a host without that reader, never a zero).
//! The child gets no stdin; its stdout goes to `arcctl`'s stderr so a JSON
//! report on stdout stays parseable.
use arc_core::process_identity::ProcessIdentity;
use arc_platform::{
    child_wait::{CpuTimeval, TerminalUsage},
    process_tree,
};
use std::{
    ffi::{OsStr, OsString},
    io,
    os::fd::AsFd,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

/// The process-tree reading's sampling period while a run is alive.
const TREE_PERIOD: Duration = Duration::from_millis(5);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct RunOutcome {
    /// `None` when the run ended by a signal.
    pub(super) exit_code: Option<i32>,
    pub(super) cpu_core_seconds: f64,
    pub(super) rusage_peak_rss_bytes: Option<u64>,
    pub(super) tree_peak_rss_bytes: Option<u64>,
    pub(super) tree_readings: u32,
}

/// Start `program args` and reap it. A start failure is an error, not a run.
pub(super) fn run_once(program: &OsStr, args: &[OsString]) -> Result<RunOutcome, String> {
    let stdout = io::stderr()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|_| start_failure(program))?;
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .spawn()
        .map_err(|_| start_failure(program))?;
    let pid = child.id();
    // The unreaped child keeps its PID, so this identity is the child's.
    let identity = ProcessIdentity::capture(pid).ok();
    let done = Arc::new(AtomicBool::new(false));
    let sampler = identity.map(|identity| {
        let done = Arc::clone(&done);
        thread::spawn(move || sample_tree(&identity, &done))
    });
    let reaped = reap(pid);
    done.store(true, Ordering::Release);
    let (tree_peak_rss_bytes, tree_readings) = sampler
        .and_then(|handle| handle.join().ok())
        .unwrap_or((None, 0));
    drop(child);
    let (status, usage) = reaped.map_err(|_| {
        format!(
            "BENCH_FAILED\nCould not observe the end of {}. Run the bench again.",
            program.to_string_lossy()
        )
    })?;
    let exit_code = libc::WIFEXITED(status).then(|| libc::WEXITSTATUS(status));
    let timeval = |value: libc::timeval| CpuTimeval {
        seconds: value.tv_sec,
        microseconds: value.tv_usec as i64,
    };
    let cpu = TerminalUsage::from_timevals(timeval(usage.ru_utime), timeval(usage.ru_stime))
        .map_err(|_| "BENCH_FAILED\nThe workload's CPU usage was invalid.".to_owned())?;
    Ok(RunOutcome {
        exit_code,
        cpu_core_seconds: cpu.total_core_seconds,
        rusage_peak_rss_bytes: max_rss_bytes(usage.ru_maxrss),
        tree_peak_rss_bytes,
        tree_readings,
    })
}

fn start_failure(program: &OsStr) -> String {
    format!(
        "BENCH_FAILED\nCould not start {}. Check the program name and PATH, then run the bench again.",
        program.to_string_lossy()
    )
}

/// Block until `pid` terminates (retrying EINTR); stop events are skipped.
fn reap(pid: u32) -> io::Result<(i32, libc::rusage)> {
    loop {
        let mut status = 0;
        // SAFETY: initialized output storage and this process's own child.
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        let observed = unsafe { libc::wait4(pid as i32, &mut status, 0, &mut usage) };
        if observed == pid as i32 {
            if libc::WIFEXITED(status) || libc::WIFSIGNALED(status) {
                return Ok((status, usage));
            }
            continue;
        }
        let error = io::Error::last_os_error();
        if observed < 0 && error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// `ru_maxrss` is bytes on macOS and KiB elsewhere.
fn max_rss_bytes(value: libc::c_long) -> Option<u64> {
    let value = u64::try_from(value).ok().filter(|v| *v > 0)?;
    if cfg!(target_os = "macos") {
        Some(value)
    } else {
        value.checked_mul(1024)
    }
}

/// The largest summed tree RSS seen and the number of non-empty readings.
fn sample_tree(identity: &ProcessIdentity, done: &AtomicBool) -> (Option<u64>, u32) {
    let mut peak: Option<u64> = None;
    let mut readings = 0u32;
    while !done.load(Ordering::Acquire) {
        let tree = process_tree::read_tree(identity);
        if !tree.is_empty() {
            readings = readings.saturating_add(1);
            let total = tree
                .iter()
                .fold(0u64, |sum, process| sum.saturating_add(process.rss_bytes));
            peak = Some(peak.map_or(total, |p| p.max(total)));
        }
        thread::sleep(TREE_PERIOD);
    }
    (peak, readings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_and_usage_come_from_the_reaped_child() {
        let sh = OsStr::new("/bin/sh");
        let ok = run_once(sh, &["-c".into(), "exit 0".into()]).unwrap();
        let failed = run_once(sh, &["-c".into(), "exit 3".into()]).unwrap();
        let killed = run_once(sh, &["-c".into(), "kill -9 $$".into()]).unwrap();
        assert_eq!(
            (ok.exit_code, failed.exit_code, killed.exit_code),
            (Some(0), Some(3), None)
        );
        assert!(ok.cpu_core_seconds.is_finite() && ok.cpu_core_seconds >= 0.0);
        assert!(run_once(OsStr::new("/nonexistent/arc-bench"), &[])
            .unwrap_err()
            .starts_with("BENCH_FAILED"));
    }
}
