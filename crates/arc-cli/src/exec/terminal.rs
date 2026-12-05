//! A controlling terminal identifies a shell job, even while it is backgrounded.
//! ARC never takes foreground ownership from the caller or its pipeline peers.
pub(crate) fn shares_job() -> bool {
    if [0, 1, 2]
        .into_iter()
        .any(|fd| unsafe { libc::tcgetpgrp(fd) } > 0)
    {
        return true;
    }
    let fd = unsafe { libc::open(c"/dev/tty".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
    if fd < 0 {
        return false;
    }
    let controlling = unsafe { libc::tcgetpgrp(fd) } > 0;
    unsafe { libc::close(fd) };
    controlling
}

/// `tcgetpgrp` succeeds only for this process's controlling terminal. Compare
/// the foreground group, rather than treating a terminal alone as evidence.
pub(super) fn foreground() -> arc_ipc::traffic::scheduling::ForegroundSignal {
    use arc_ipc::traffic::scheduling::ForegroundSignal;
    let group = unsafe { libc::getpgrp() };
    if group <= 0 {
        return ForegroundSignal::Unknown;
    }
    let classify = |foreground| {
        if foreground == group {
            ForegroundSignal::Foreground
        } else {
            ForegroundSignal::Background
        }
    };
    for fd in [0, 1, 2] {
        let foreground = unsafe { libc::tcgetpgrp(fd) };
        if foreground > 0 {
            return classify(foreground);
        }
    }
    let fd = unsafe { libc::open(c"/dev/tty".as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return ForegroundSignal::Unknown;
    }
    let foreground = unsafe { libc::tcgetpgrp(fd) };
    unsafe { libc::close(fd) };
    if foreground <= 0 {
        ForegroundSignal::Unknown
    } else {
        classify(foreground)
    }
}
