//! Supervise the one explicit invocation and never record a cancelled run.
//!
//! The observer stays in its caller's process group and session. It forks a
//! supervisor process; the supervisor forks the gated workload in the same
//! session and process group as the observer, then leaves that group itself.
//! A shared session or process group is never evidence of ownership.
//!
//! Signals the observer receives are recorded in shared memory and written
//! to a pipe the supervisor reads. The gated workload makes a logical launch
//! decision using the same atomic word as the first recorded cancellation.
//! A cancellation before that decision prevents execution; one afterwards
//! can still precede exec, especially with an inherited blocked signal. A
//! cancellation before that decision kills the gated workload, even if it is
//! stopped. After launch
//! the signal is forwarded to the workload's owned processes, except to
//! members believed to have received a group signal. The witness does not
//! reliably associate concurrent signals or account for group changes. Once
//! the cancelled workload exits, identified survivors are terminated.
//! Successful runs leave surviving descendants alone. A sentinel
//! the supervisor places in the observer's process
//! group stops and continues with that group; the supervisor applies each
//! stop and continue to the workload. If the observer ends, the supervisor
//! terminates the workload.
#[path = "launch.rs"]
mod launch;
#[path = "report.rs"]
mod report;
#[path = "signals.rs"]
mod signals;
#[path = "tree.rs"]
mod tree;
#[path = "watch.rs"]
mod watch;
use arc_core::process_identity::ProcessIdentity;
use launch::Hooks;
use std::{
    ffi::{CString, OsString},
    io,
    os::{fd::AsRawFd, unix::ffi::OsStrExt, unix::process::ExitStatusExt},
    path::Path,
    process::ExitStatus,
    sync::atomic::{AtomicI32, AtomicPtr, Ordering},
};

const FORWARDED: [i32; 6] = [
    libc::SIGTERM,
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGUSR1,
    libc::SIGUSR2,
];
static CANCEL_FD: AtomicI32 = AtomicI32::new(-1);
static SIGNAL_STATE: AtomicPtr<signals::State> = AtomicPtr::new(std::ptr::null_mut());

extern "C" fn receive(signal: i32) {
    #[cfg(target_os = "macos")]
    let errno = unsafe { libc::__error() };
    #[cfg(target_os = "linux")]
    let errno = unsafe { libc::__errno_location() };
    let saved = unsafe { *errno };
    let state = SIGNAL_STATE.load(Ordering::Acquire);
    let fd = CANCEL_FD.load(Ordering::SeqCst);
    if !state.is_null() {
        unsafe { &*state }.receive(signal, fd);
    }
    unsafe { *errno = saved };
}

/// The supervisor's monotonic and wall-clock bounds of the launched workload.
#[derive(Debug, Clone, Copy)]
pub(super) struct Timing {
    pub(super) started_at_ms: u64,
    pub(super) finished_at_ms: u64,
    pub(super) elapsed_ns: u64,
}

#[derive(Debug)]
pub(super) enum Run {
    NotStarted {
        signal: i32,
    },
    Reaped {
        status: ExitStatus,
        cancelled: Option<i32>,
        timing: Timing,
        root: ProcessIdentity,
    },
    /// Cancelled after launch, with identified survivors left unconfirmed.
    CleanupIncomplete {
        error: io::Error,
        signal: i32,
    },
}

pub(super) struct Supervisor {
    prior: Vec<(i32, libc::sigaction)>,
    prior_sigchld: Option<libc::sigaction>,
    cancel: (std::os::fd::OwnedFd, std::os::fd::OwnedFd),
    shared: signals::Mapping,
}
impl Supervisor {
    pub(super) fn install() -> io::Result<Self> {
        let cancel = launch::pipe()?;
        let shared = signals::Mapping::new()?;
        launch::nonblocking(&cancel.0)?;
        launch::nonblocking(&cancel.1)?;
        CANCEL_FD.store(cancel.1.as_raw_fd(), Ordering::SeqCst);
        SIGNAL_STATE.store(shared.as_ptr(), Ordering::Release);
        let mut guard = Self {
            prior: Vec::new(),
            prior_sigchld: None,
            cancel,
            shared,
        };
        // SIG_IGN or SA_NOCLDWAIT would make the kernel reap our supervisor
        // before waitpid can collect its report. Restore the exact disposition
        // when this observer ends, and pass it through to the workload.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            let mut old: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = libc::SIG_DFL;
            libc::sigemptyset(&mut action.sa_mask);
            if libc::sigaction(libc::SIGCHLD, &action, &mut old) != 0 {
                return Err(io::Error::last_os_error());
            }
            guard.prior_sigchld = Some(old);
        }
        for signal in FORWARDED {
            unsafe {
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(signal, std::ptr::null(), &mut old) != 0 {
                    return Err(io::Error::last_os_error());
                }
                // A signal the caller ignores stays ignored and is not forwarded.
                if old.sa_sigaction == libc::SIG_IGN {
                    continue;
                }
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = receive as *const () as usize;
                action.sa_flags = libc::SA_RESTART;
                libc::sigfillset(&mut action.sa_mask);
                if libc::sigaction(signal, &action, &mut old) != 0 {
                    return Err(io::Error::last_os_error());
                }
                guard.prior.push((signal, old));
            }
        }
        Ok(guard)
    }

    pub(super) fn run(&self, program: &Path, argv: &[OsString]) -> io::Result<Run> {
        self.run_with(program, argv, Hooks::default())
    }

    fn run_with(&self, program: &Path, argv: &[OsString], hooks: Hooks) -> io::Result<Run> {
        let program = CString::new(program.as_os_str().as_bytes())
            .map_err(|_| io::ErrorKind::InvalidInput)?;
        let args = argv
            .iter()
            .map(|a| CString::new(a.as_bytes()).map_err(|_| io::ErrorKind::InvalidInput))
            .collect::<Result<Vec<_>, _>>()?;
        let (report_read, report_write) = launch::pipe()?;
        let (life_read, life_write) = launch::pipe()?;
        let (ready_read, ready_write) = launch::pipe()?;
        let (ack_read, ack_write) = launch::pipe()?;
        let group = unsafe { libc::getpgrp() };
        // The supervisor starts with every signal blocked and sets its own.
        let mask = launch::block_all();
        let pid = unsafe { libc::fork() };
        if pid < 0 {
            let error = io::Error::last_os_error();
            launch::set_mask(&mask);
            return Err(error);
        }
        if pid == 0 {
            #[cfg(test)]
            for fd in &hooks.close_in_supervisor {
                unsafe { libc::close(*fd) };
            }
            drop(report_read);
            drop(life_write);
            drop(ready_read);
            drop(ack_write);
            watch::supervise(
                watch::Start {
                    program,
                    args,
                    prior: &self.prior,
                    prior_sigchld: self.prior_sigchld.as_ref().expect("installed SIGCHLD"),
                    forwarded: &FORWARDED,
                    mask,
                    group,
                    cancel: self.cancel.0.as_raw_fd(),
                    cancel_write: self.cancel.1.as_raw_fd(),
                    life: life_read,
                    ready: ready_write,
                    ack: ack_read,
                    shared: self.shared.state(),
                    hooks,
                },
                report_write,
            );
        }
        drop(hooks);
        self.shared.state().supervisor(pid);
        drop(report_write);
        drop(life_read);
        drop(ready_write);
        drop(ack_read);
        launch::set_mask(&mask);
        // The supervisor watches `life_write` for this observer's end, so it
        // stays open until the supervisor has reported and been reaped.
        let ready = launch::read_byte(ready_read.as_raw_fd());
        if matches!(ready, Ok(Some(_))) {
            self.shared.state().finish();
            let _ = launch::write_all(ack_write.as_raw_fd(), &[1]);
        }
        drop(ack_write);
        let bytes = launch::read_to_end(report_read.as_raw_fd());
        self.shared.state().finish();
        self.shared.state().supervisor(0);
        while !self.shared.state().quiescent() {
            std::thread::yield_now();
        }
        let reaped = launch::reap(pid);
        drop(life_write);
        let bytes = bytes?;
        reaped?;
        report::decode(&bytes)?
            .ok_or_else(|| io::Error::other("the savings supervisor ended without a report"))
    }

    /// The signal that cancelled the supervised run, if any was received.
    pub(super) fn cancellation(&self) -> Option<i32> {
        self.shared.state().cancelled()
    }

    /// Report a diagnostic, then end with the cancelling signal.
    pub(super) fn abandon(&self, report: &str, signal: i32) -> ! {
        eprintln!("{report}");
        reraise(signal)
    }
}
impl Drop for Supervisor {
    fn drop(&mut self) {
        self.shared.state().finish();
        SIGNAL_STATE.store(std::ptr::null_mut(), Ordering::Release);
        for (signal, old) in &self.prior {
            unsafe { libc::sigaction(*signal, old, std::ptr::null_mut()) };
        }
        if let Some(old) = &self.prior_sigchld {
            unsafe { libc::sigaction(libc::SIGCHLD, old, std::ptr::null_mut()) };
        }
        while !self.shared.state().quiescent() {
            std::thread::yield_now();
        }
        CANCEL_FD.store(-1, Ordering::SeqCst);
    }
}

/// The diagnostic for `Run::CleanupIncomplete`, naming unresolved PIDs.
pub(super) fn incomplete_report(error: &io::Error) -> String {
    format!(
        "SAVINGS_CLEANUP_INCOMPLETE\n{error}. No observation was recorded; the workload was not retried."
    )
}

pub(super) fn reraise(signal: i32) -> ! {
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, signal);
        libc::pthread_sigmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
        libc::raise(signal);
        libc::_exit(128 + signal)
    }
}

pub(super) fn exit_status(raw: i32) -> ExitStatus {
    ExitStatus::from_raw(raw)
}

#[cfg(all(test, target_os = "macos"))]
#[path = "supervise_interleavings_tests.rs"]
mod interleavings_tests;
#[cfg(all(test, target_os = "macos"))]
#[path = "supervise_regression_tests.rs"]
mod regression_tests;
#[cfg(test)]
#[path = "supervise_tests.rs"]
mod tests;
