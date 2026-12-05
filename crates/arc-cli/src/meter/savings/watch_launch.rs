//! Sentinel and gated root creation for the savings supervisor.
use super::{discard, launch, signals};
use launch::Hooks;
use std::{
    ffi::CString,
    io,
    os::fd::{AsRawFd, OwnedFd},
    sync::atomic::{AtomicPtr, Ordering},
    time::Instant,
};

/// The shared state the sentinel's witness handler records into.
static WITNESS: AtomicPtr<signals::State> = AtomicPtr::new(std::ptr::null_mut());
#[cfg(test)]
static WITNESS_NOTIFY: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

extern "C" fn witness(signal: i32) {
    #[cfg(target_os = "macos")]
    let errno = unsafe { libc::__error() };
    #[cfg(target_os = "linux")]
    let errno = unsafe { libc::__errno_location() };
    let saved = unsafe { *errno };
    let state = WITNESS.load(Ordering::SeqCst);
    if !state.is_null() {
        unsafe { &*state }.witness(signal);
    }
    #[cfg(test)]
    {
        let fd = WITNESS_NOTIFY.load(Ordering::SeqCst);
        if fd >= 0 {
            let byte = signal as u8;
            unsafe { libc::write(fd, (&byte as *const u8).cast(), 1) };
        }
    }
    unsafe { *errno = saved };
}

/// The sentinel's control descriptors held by the supervisor.
pub(super) struct Sentinel {
    pub(super) pid: libc::pid_t,
    /// End-of-file ends the sentinel; each byte written is echoed on `ack`.
    pub(super) ping: OwnedFd,
    /// Nonblocking; receives the sentinel's echo of each ping.
    pub(super) ack: OwnedFd,
}

pub(super) struct Dispositions<'a> {
    pub(super) prior: &'a [(i32, libc::sigaction)],
    pub(super) sigchld: &'a libc::sigaction,
    pub(super) mask: &'a libc::sigset_t,
}

/// Fork the sentinel into the observer's process group. It stops and
/// continues with that group, counts each forwarded signal the group
/// receives, echoes each ping byte, and otherwise waits for this process to
/// end. A caught signal pending when a ping arrives is handled before the
/// sentinel returns from `read`, so its count precedes the echo.
pub(super) fn sentinel(
    group: libc::pid_t,
    mask: &libc::sigset_t,
    forwarded: &[i32],
    inherited: &[i32],
    shared: &signals::State,
    #[cfg(test)] witness_notify: Option<i32>,
) -> io::Result<Sentinel> {
    let (read, write) = launch::pipe()?;
    let (ack_read, ack_write) = launch::pipe()?;
    launch::nonblocking(&ack_read)?;
    WITNESS.store(shared as *const signals::State as *mut _, Ordering::SeqCst);
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(io::Error::last_os_error());
    }
    if pid == 0 {
        unsafe {
            #[cfg(test)]
            WITNESS_NOTIFY.store(witness_notify.unwrap_or(-1), Ordering::SeqCst);
            for fd in
                inherited
                    .iter()
                    .copied()
                    .chain([write.as_raw_fd(), ack_read.as_raw_fd(), 0, 1, 2])
            {
                libc::close(fd);
            }
            if libc::setpgid(0, group) != 0 {
                libc::_exit(1);
            }
            let mut unblock: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut unblock);
            for signal in forwarded.iter().copied() {
                // Caught, not ignored, so a group delivery is observed. No
                // restart: a pending signal interrupts the read at once.
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = witness as *const () as usize;
                libc::sigfillset(&mut action.sa_mask);
                if libc::sigaction(signal, &action, std::ptr::null_mut()) != 0 {
                    libc::_exit(1);
                }
                libc::sigaddset(&mut unblock, signal);
            }
            libc::signal(libc::SIGPIPE, libc::SIG_IGN);
            libc::signal(libc::SIGCHLD, libc::SIG_DFL);
            // Stop signals keep the caller's mask; forwarded signals are
            // counted even when the caller blocks them.
            libc::sigprocmask(libc::SIG_SETMASK, mask, std::ptr::null_mut());
            libc::sigprocmask(libc::SIG_UNBLOCK, &unblock, std::ptr::null_mut());
            let mut byte = 0u8;
            loop {
                let n = libc::read(read.as_raw_fd(), (&mut byte as *mut u8).cast(), 1);
                if n == 1 {
                    libc::write(ack_write.as_raw_fd(), (&byte as *const u8).cast(), 1);
                } else if n == 0 || launch::errno() != libc::EINTR {
                    libc::_exit(0)
                }
            }
        }
    }
    drop(read);
    drop(ack_write);
    // Also join from this side, so the group is set before the launch.
    unsafe { libc::setpgid(pid, group) };
    if unsafe { libc::getpgid(pid) } != group {
        discard(pid);
        return Err(io::Error::other(
            "the savings sentinel could not join the observer's process group",
        ));
    }
    Ok(Sentinel {
        pid,
        ping: write,
        ack: ack_read,
    })
}

/// Fork the workload root in the caller's session and group, gated before exec. Returns its
/// PID, the launch descriptor and the exec-failure descriptor.
pub(super) fn launch_root(
    program: &CString,
    args: &[CString],
    dispositions: Dispositions<'_>,
    marker: Option<&OwnedFd>,
    shared: &signals::State,
    hooks: &Hooks,
    inherited: &[i32],
) -> io::Result<(libc::pid_t, OwnedFd, OwnedFd, Instant, u64)> {
    let Dispositions {
        prior,
        sigchld: prior_sigchld,
        mask,
    } = dispositions;
    let mut pointers: Vec<*const libc::c_char> = args.iter().map(|a| a.as_ptr()).collect();
    pointers.push(std::ptr::null());
    let (go_read, go_write) = launch::pipe()?;
    let (error_read, error_write) = launch::pipe()?;
    let marker = marker.map(|fd| fd.as_raw_fd());
    let before_exec = hooks
        .before_exec
        .as_ref()
        .map(|(notify, hold)| (notify.as_raw_fd(), hold.as_raw_fd()));
    #[cfg(test)]
    let close_hooks = hooks.child_fds(true);
    let stop_root = hooks.stop_root;
    let started = Instant::now();
    let started_at_ms = arc_ipc::locality::now_ms().unwrap_or(0);
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(io::Error::last_os_error());
    }
    if pid == 0 {
        // SAFETY: only signal-safe syscalls run here; every signal is blocked.
        unsafe {
            libc::close(go_write.as_raw_fd());
            libc::close(error_read.as_raw_fd());
            for fd in inherited {
                libc::close(*fd);
            }
            #[cfg(test)]
            for fd in &close_hooks {
                libc::close(*fd);
            }
            let failure = error_write.as_raw_fd();
            // F_DUPFD clears close-on-exec, so the workload inherits it.
            if let Some(marker) = marker {
                if libc::fcntl(marker, libc::F_DUPFD, 3) < 0 {
                    launch::child_failure(failure);
                }
            }
            if stop_root == Some(false) {
                libc::raise(libc::SIGSTOP);
            }
            let mut byte = 0u8;
            if libc::read(go_read.as_raw_fd(), (&mut byte as *mut u8).cast(), 1) != 1 {
                libc::_exit(125);
            }
            if stop_root == Some(true) {
                libc::raise(libc::SIGSTOP);
            }
            for (signal, _) in prior {
                // exec resets caught dispositions to default. Do so before
                // unblocking as well, so a pre-exec cancellation cannot be
                // swallowed by a handler inherited from the observer.
                if libc::signal(*signal, libc::SIG_DFL) == libc::SIG_ERR {
                    launch::child_failure(failure);
                }
            }
            // Match std::process::Command: Rust itself ignores SIGPIPE, but
            // an executed native program receives the default action.
            libc::signal(libc::SIGPIPE, libc::SIG_DFL);
            if libc::sigaction(libc::SIGCHLD, prior_sigchld, std::ptr::null_mut()) != 0 {
                launch::child_failure(failure);
            }
            // The observer records cancellation directly in shared memory,
            // independently of the supervisor's forwarding loop.
            if let Some(signal) = shared.cancelled() {
                end_with(signal);
            }
            // Fixture barrier after the early check, before the launch
            // decision, unmask and exec.
            if let Some((notify, hold)) = before_exec {
                if libc::write(notify, (&byte as *const u8).cast(), 1) != 1
                    || libc::read(hold, (&mut byte as *mut u8).cast(), 1) != 1
                {
                    libc::_exit(125);
                }
                libc::close(notify);
                libc::close(hold);
            }
            // The launch decision. A cancellation recorded before it ends
            // the root here, whatever the caller's inherited mask; one
            // recorded after it may still precede exec and is forwarded by
            // the supervisor; an inherited blocked signal can remain pending.
            if let Some(signal) = shared.begin_exec() {
                end_with(signal);
            }
            if libc::sigprocmask(libc::SIG_SETMASK, mask, std::ptr::null_mut()) != 0 {
                launch::child_failure(failure);
            }
            libc::execv(program.as_ptr(), pointers.as_ptr());
            launch::child_failure(failure);
        }
    }
    Ok((pid, go_write, error_read, started, started_at_ms))
}

/// End the gated root, before it executes, with the cancelling signal's
/// default action. Signal-safe.
unsafe fn end_with(signal: i32) -> ! {
    libc::signal(signal, libc::SIG_DFL);
    let mut set = std::mem::zeroed();
    libc::sigemptyset(&mut set);
    libc::sigaddset(&mut set, signal);
    libc::sigprocmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
    libc::kill(libc::getpid(), signal);
    libc::_exit(128 + signal)
}
