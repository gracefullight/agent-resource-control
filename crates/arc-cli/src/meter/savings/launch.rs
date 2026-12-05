//! Descriptors, signal masks and fixture hooks shared by the observer, its
//! supervisor process and the gated workload.
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};

/// A close-on-exec pipe: `(read, write)`.
pub(super) fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let pair = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    for fd in [&pair.0, &pair.1] {
        if unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(pair)
}

pub(super) fn nonblocking(fd: &OwnedFd) -> io::Result<()> {
    let flags = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFL) };
    if flags < 0
        || unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Block every signal on this thread and return the previous mask.
pub(super) fn block_all() -> libc::sigset_t {
    unsafe {
        let mut all = std::mem::zeroed();
        let mut old = std::mem::zeroed();
        libc::sigfillset(&mut all);
        libc::pthread_sigmask(libc::SIG_BLOCK, &all, &mut old);
        old
    }
}

pub(super) fn set_mask(mask: &libc::sigset_t) {
    unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, mask, std::ptr::null_mut()) };
}

pub(super) fn errno() -> i32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

/// Report `errno` on `fd` and end a forked child. Signal-safe.
pub(super) unsafe fn child_failure(fd: i32) -> ! {
    let error = errno();
    libc::write(
        fd,
        (&error as *const i32).cast(),
        std::mem::size_of::<i32>(),
    );
    libc::_exit(127)
}

/// Read exactly one byte, retrying interruptions; `None` on end-of-file.
pub(super) fn read_byte(fd: i32) -> io::Result<Option<u8>> {
    let mut byte = 0u8;
    loop {
        match unsafe { libc::read(fd, (&mut byte as *mut u8).cast(), 1) } {
            1 => return Ok(Some(byte)),
            0 => return Ok(None),
            _ if errno() == libc::EINTR => continue,
            _ => return Err(io::Error::last_os_error()),
        }
    }
}

pub(super) fn write_all(fd: i32, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            return Err(io::Error::last_os_error());
        }
        bytes = &bytes[n as usize..];
    }
    Ok(())
}

pub(super) fn read_to_end(fd: i32) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer = [0u8; 512];
    loop {
        let n = unsafe { libc::read(fd, buffer.as_mut_ptr().cast(), buffer.len()) };
        if n < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            return Err(io::Error::last_os_error());
        }
        if n == 0 || out.len() > 1 << 20 {
            return Ok(out);
        }
        out.extend_from_slice(&buffer[..n as usize]);
    }
}

/// Wait for and reap one direct child, retrying interruptions.
pub(super) fn reap(pid: libc::pid_t) -> io::Result<i32> {
    let mut status = 0;
    loop {
        if unsafe { libc::waitpid(pid, &mut status, 0) } == pid {
            return Ok(status);
        }
        if errno() != libc::EINTR {
            return Err(io::Error::last_os_error());
        }
    }
}

/// Unit-fixture control points. Production runs use the default.
#[derive(Default)]
pub(super) struct Hooks {
    /// Test-controller descriptors needed only by the observer's threads.
    #[cfg(test)]
    pub(super) close_in_supervisor: Vec<i32>,
    /// Hold the supervisor before it creates the group sentinel.
    pub(super) before_sentinel: Option<(OwnedFd, OwnedFd)>,
    /// The supervisor writes the workload PID to `.0`, then reads one byte
    /// from `.1` before it makes the launch decision.
    pub(super) before_go: Option<(OwnedFd, OwnedFd)>,
    /// After receiving launch, the workload writes one byte to `.0` and
    /// reads one byte from `.1` after its early check, before its launch
    /// decision, unmask and exec.
    pub(super) before_exec: Option<(OwnedFd, OwnedFd)>,
    /// Hold the supervisor after it releases the root, before forwarding.
    pub(super) before_forward: Option<(OwnedFd, OwnedFd)>,
    /// Hold after the first exit drain, before the final observer handshake.
    pub(super) after_exit: Option<(OwnedFd, OwnedFd)>,
    /// Hold after acknowledgement, reader quiescence and the final drain.
    pub(super) after_final_drain: Option<(OwnedFd, OwnedFd)>,
    /// The workload stops itself before (`false`) or after (`true`) it
    /// receives launch.
    pub(super) stop_root: Option<bool>,
    /// The supervisor writes each forwarded cancellation signal here.
    pub(super) forwarded: Option<OwnedFd>,
    /// Test-only notifications from the sentinel and classification at each
    /// forwarding decision. Each uses a distinct pipe.
    #[cfg(test)]
    pub(super) witnessed: Option<OwnedFd>,
    #[cfg(test)]
    pub(super) forwarding_kind: Option<OwnedFd>,
    /// Replaces the SIGKILL used to terminate cancelled survivors.
    pub(super) kill: Option<fn(u32) -> io::Result<()>>,
}

#[cfg(test)]
impl Hooks {
    /// Hooks unrelated to a forked child must not keep fixture pipes open.
    pub(super) fn child_fds(&self, root: bool) -> Vec<i32> {
        let mut fds = Vec::new();
        let mut pair = |value: &Option<(OwnedFd, OwnedFd)>| {
            if let Some((a, b)) = value {
                fds.extend([a.as_raw_fd(), b.as_raw_fd()]);
            }
        };
        pair(&self.before_sentinel);
        pair(&self.before_go);
        pair(&self.before_forward);
        pair(&self.after_exit);
        pair(&self.after_final_drain);
        if !root {
            pair(&self.before_exec);
        }
        if let Some(fd) = &self.forwarded {
            fds.push(fd.as_raw_fd());
        }
        if let Some(fd) = &self.forwarding_kind {
            fds.push(fd.as_raw_fd());
        }
        // The sentinel uses witnessed to report group deliveries.
        if root {
            if let Some(fd) = &self.witnessed {
                fds.push(fd.as_raw_fd());
            }
        }
        fds
    }
}

pub(super) fn pause(slot: &mut Option<(OwnedFd, OwnedFd)>, message: &[u8]) {
    if let Some((notify, hold)) = slot.take() {
        let _ = write_all(notify.as_raw_fd(), message);
        let _ = read_byte(hold.as_raw_fd());
    }
}
