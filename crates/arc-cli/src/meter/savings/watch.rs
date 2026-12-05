//! The supervisor process. It runs forked from the observer, outside the
//! observer's process group, and reports exactly one result before exiting.
#[path = "watch_launch.rs"]
mod watch_launch;
#[path = "watch_witness.rs"]
mod watch_witness;
use super::{
    exit_status, launch,
    launch::Hooks,
    report::{encode, Outcome},
    signals,
    tree::{self, Tree},
    Run, Timing,
};
use arc_core::process_identity::ProcessIdentity;
use std::{
    ffi::CString,
    io,
    os::fd::{AsRawFd, OwnedFd},
    sync::atomic::{AtomicI32, Ordering},
};
use watch_launch::{launch_root, sentinel, Dispositions};
use watch_witness::Witness;

pub(super) struct Start<'a> {
    pub(super) program: CString,
    pub(super) args: Vec<CString>,
    /// The observer's dispositions before it installed its handlers.
    pub(super) prior: &'a [(i32, libc::sigaction)],
    pub(super) prior_sigchld: &'a libc::sigaction,
    pub(super) forwarded: &'a [i32],
    /// The observer's signal mask before the fork.
    pub(super) mask: libc::sigset_t,
    /// The observer's process group, which the sentinel joins.
    pub(super) group: libc::pid_t,
    pub(super) cancel: i32,
    pub(super) cancel_write: i32,
    /// End-of-file here means the observer has ended.
    pub(super) life: OwnedFd,
    pub(super) ready: OwnedFd,
    pub(super) ack: OwnedFd,
    pub(super) shared: &'a signals::State,
    pub(super) hooks: Hooks,
}

static CHILD_FD: AtomicI32 = AtomicI32::new(-1);
extern "C" fn child_event(_: i32) {
    #[cfg(target_os = "macos")]
    let errno = unsafe { libc::__error() };
    #[cfg(target_os = "linux")]
    let errno = unsafe { libc::__errno_location() };
    let saved = unsafe { *errno };
    let byte = 1u8;
    unsafe {
        libc::write(
            CHILD_FD.load(Ordering::SeqCst),
            (&byte as *const u8).cast(),
            1,
        )
    };
    unsafe { *errno = saved };
}

pub(super) fn supervise(start: Start<'_>, report: OwnedFd) -> ! {
    let outcome = match run(start, report.as_raw_fd()) {
        Ok(outcome) => outcome,
        Err(error) => Outcome::Failed(error),
    };
    let _ = launch::write_all(report.as_raw_fd(), &encode(&outcome));
    unsafe { libc::_exit(0) }
}

/// Kill and reap a direct child that has not been reaped.
fn discard(pid: libc::pid_t) {
    unsafe { libc::kill(pid, libc::SIGKILL) };
    let _ = launch::reap(pid);
}

fn drain(fd: i32) -> Vec<i32> {
    let mut signals = Vec::new();
    let mut buffer = [0u8; 64];
    loop {
        let n = unsafe { libc::read(fd, buffer.as_mut_ptr().cast(), buffer.len()) };
        if n <= 0 {
            if n < 0 && launch::errno() == libc::EINTR {
                continue;
            }
            return signals;
        }
        signals.extend(buffer[..n as usize].iter().map(|b| i32::from(*b)));
    }
}

/// Whether the observer has ended. Its write end is held only by it.
fn observer_ended(fd: i32) -> bool {
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    unsafe { libc::poll(&mut poll, 1, 0) > 0 }
}

/// An in-flight observer handler may have loaded the root PID. Don't reap it
/// until that handler finishes, unless the observer has died. Its death also
/// destroys every handler, so a stale reader count cannot block cleanup.
fn wait_handlers(shared: &signals::State, life: i32) -> bool {
    while !shared.quiescent() {
        if observer_ended(life) {
            return false;
        }
        let mut fd = libc::pollfd {
            fd: life,
            events: libc::POLLIN,
            revents: 0,
        };
        unsafe { libc::poll(&mut fd, 1, 10) };
    }
    !observer_ended(life)
}

fn run(start: Start<'_>, report: i32) -> io::Result<Outcome> {
    let Start {
        program,
        args,
        prior,
        prior_sigchld,
        forwarded,
        mask,
        group,
        cancel,
        cancel_write,
        life,
        ready,
        ack,
        shared,
        mut hooks,
    } = start;
    let (child_read, child_write) = launch::pipe()?;
    launch::nonblocking(&child_read)?;
    launch::nonblocking(&child_write)?;
    CHILD_FD.store(child_write.as_raw_fd(), Ordering::SeqCst);
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = child_event as *const () as usize;
        action.sa_flags = libc::SA_RESTART;
        libc::sigfillset(&mut action.sa_mask);
        if libc::sigaction(libc::SIGCHLD, &action, std::ptr::null_mut()) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    launch::pause(
        &mut hooks.before_sentinel,
        &(unsafe { libc::getpid() } as u32).to_le_bytes(),
    );
    let sentinel_fds = [
        cancel,
        cancel_write,
        life.as_raw_fd(),
        ready.as_raw_fd(),
        ack.as_raw_fd(),
        report.as_raw_fd(),
        child_read.as_raw_fd(),
        child_write.as_raw_fd(),
    ];
    #[cfg(test)]
    let sentinel_fds = {
        let mut fds = sentinel_fds.to_vec();
        fds.extend(hooks.child_fds(false));
        fds
    };
    let sentinel = sentinel(
        group,
        &mask,
        forwarded,
        &sentinel_fds,
        shared,
        #[cfg(test)]
        hooks.witnessed.as_ref().map(AsRawFd::as_raw_fd),
    )?;
    let marker = match tree::marker() {
        Ok(marker) => marker,
        Err(error) => {
            discard(sentinel.pid);
            return Err(error);
        }
    };
    let launched = launch_root(
        &program,
        &args,
        Dispositions {
            prior,
            sigchld: prior_sigchld,
            mask: &mask,
        },
        marker.as_ref(),
        shared,
        &hooks,
        &[
            cancel,
            cancel_write,
            life.as_raw_fd(),
            ready.as_raw_fd(),
            ack.as_raw_fd(),
            report.as_raw_fd(),
            child_read.as_raw_fd(),
            child_write.as_raw_fd(),
            sentinel.ping.as_raw_fd(),
            sentinel.ack.as_raw_fd(),
        ],
    );
    // The root owns the launch barriers after the fork; retaining copies in
    // the supervisor can keep a fixture pipe open after its owner dies.
    drop(hooks.before_exec.take());
    let (root_pid, go, error, started, started_at_ms) = match launched {
        Ok(fds) => fds,
        Err(error) => {
            discard(sentinel.pid);
            return Err(error);
        }
    };
    // Fork the gated root before leaving the caller's group. Both the root
    // and sentinel then receive a group stop, even while this supervisor is
    // free to react to an individually resumed observer's cancellation.
    if unsafe { libc::setpgid(0, 0) } != 0 {
        let error = io::Error::last_os_error();
        discard(root_pid);
        discard(sentinel.pid);
        return Err(error);
    }
    launch::set_mask(&mask);
    let root = match ProcessIdentity::capture(root_pid as u32).and_then(|root| {
        Tree::new(root.clone(), marker.as_ref(), Some(sentinel.pid as u32)).map(|tree| (root, tree))
    }) {
        Ok(root) => root,
        Err(error) => {
            wait_handlers(shared, life.as_raw_fd());
            discard(root_pid);
            discard(sentinel.pid);
            return Err(error);
        }
    };
    let (root, mut tree) = root;
    if let Some((notify, hold)) = hooks.before_go.take() {
        let _ = launch::write_all(notify.as_raw_fd(), &(root_pid as u32).to_le_bytes());
        let _ = launch::read_byte(hold.as_raw_fd());
    }
    // The launch decision. Any cancellation already received, or the
    // observer's end, prevents execution: the gated child is killed, which
    // succeeds even if it is stopped.
    let pending = drain(cancel);
    let ended = observer_ended(life.as_raw_fd());
    if let Some(signal) = pending
        .first()
        .copied()
        .or_else(|| shared.cancelled())
        .or(ended.then_some(libc::SIGKILL))
    {
        wait_handlers(shared, life.as_raw_fd());
        discard(root_pid);
        discard(sentinel.pid);
        return Ok(Outcome::Run(Run::NotStarted { signal }));
    }
    // The root may be stopped; the byte waits in the pipe.
    let _ = launch::write_all(go.as_raw_fd(), &[1]);
    drop(go);
    if let Some((notify, hold)) = hooks.before_forward.take() {
        let _ = launch::write_all(notify.as_raw_fd(), &[1]);
        let _ = launch::read_byte(hold.as_raw_fd());
    }
    let mut cancelled: Option<i32> = None;
    let mut witness = Witness::new(sentinel);
    let mut stopped = false;
    let mut sentinel_live = true;
    let mut life_open = true;
    let elapsed = loop {
        let mut fds = [
            libc::pollfd {
                fd: cancel,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: child_read.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: life.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let count = if life_open { 3 } else { 2 };
        unsafe { libc::poll(fds.as_mut_ptr(), count, 100) };
        drain(child_read.as_raw_fd());
        for signal in drain(cancel) {
            cancelled.get_or_insert(signal);
            let direct = sentinel_live && !stopped && witness.group_delivered(shared, signal);
            #[cfg(test)]
            if let Some(fd) = hooks.forwarding_kind.as_ref() {
                let _ = launch::write_all(fd.as_raw_fd(), &[u8::from(direct)]);
            }
            forward(
                &mut tree,
                signal,
                direct.then_some(group),
                hooks.forwarded.as_ref(),
            );
        }
        if life_open && observer_ended(life.as_raw_fd()) {
            life_open = false;
            cancelled.get_or_insert(libc::SIGKILL);
            forward(&mut tree, libc::SIGKILL, None, None);
        }
        if sentinel_live {
            let mut raw = 0;
            let options = libc::WNOHANG | libc::WUNTRACED | libc::WCONTINUED;
            let pid = witness.sentinel.pid;
            if unsafe { libc::waitpid(pid, &mut raw, options) } == pid {
                if libc::WIFSTOPPED(raw) && !stopped {
                    stopped = true;
                    if cancelled.is_none() {
                        tree.forward(libc::SIGSTOP);
                    }
                } else if libc::WIFCONTINUED(raw) && stopped {
                    stopped = false;
                    tree.forward(libc::SIGCONT);
                } else if libc::WIFEXITED(raw) || libc::WIFSIGNALED(raw) {
                    sentinel_live = false;
                }
            }
        }
        // Observe the exit without reaping: until it is reaped, the root's
        // PID cannot be reused while a handler may still signal the root.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let exited = unsafe {
            libc::waitid(
                libc::P_PID,
                root_pid as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        } == 0
            && [libc::CLD_EXITED, libc::CLD_KILLED, libc::CLD_DUMPED].contains(&info.si_code);
        if exited {
            break started.elapsed();
        }
        tree.refresh(false);
    };
    let finished_at_ms = arc_ipc::locality::now_ms().unwrap_or(0);
    for signal in drain(cancel) {
        cancelled.get_or_insert(signal);
    }
    launch::pause(&mut hooks.after_exit, &[1]);
    // The observer commits completion only after processing any signal it
    // received. A signal preceding this acknowledgement therefore cannot be
    // lost between our last poll and descendant cleanup.
    let acknowledged = launch::write_all(ready.as_raw_fd(), &[1]).is_ok()
        && launch::read_byte(ack.as_raw_fd()).ok().flatten().is_some();
    let observer_alive = wait_handlers(shared, life.as_raw_fd());
    for signal in drain(cancel) {
        cancelled.get_or_insert(signal);
    }
    launch::pause(&mut hooks.after_final_drain, &[1]);
    cancelled = cancelled
        .or_else(|| shared.cancelled())
        .or((!acknowledged || !observer_alive).then_some(libc::SIGKILL));
    let sentinel_pid = witness.sentinel.pid;
    let finish = |live: bool| {
        if live {
            discard(sentinel_pid);
        }
    };
    if let Some(signal) = cancelled {
        let result = match hooks.kill {
            Some(kill) => tree.terminate_with_kill(&mut |pid| kill(pid)),
            None => tree.terminate(),
        };
        if let Err(error) = result {
            let _ = launch::reap(root_pid);
            finish(sentinel_live);
            return Ok(Outcome::Run(Run::CleanupIncomplete { error, signal }));
        }
    }
    wait_handlers(shared, life.as_raw_fd());
    let raw = launch::reap(root_pid)?;
    finish(sentinel_live);
    let mut failure = 0i32;
    let n = unsafe {
        libc::read(
            error.as_raw_fd(),
            (&mut failure as *mut i32).cast(),
            std::mem::size_of::<i32>(),
        )
    };
    if n == std::mem::size_of::<i32>() as isize && cancelled.is_none() {
        return Err(io::Error::from_raw_os_error(failure));
    }
    let elapsed_ns = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
    Ok(Outcome::Run(Run::Reaped {
        status: exit_status(raw),
        cancelled,
        timing: Timing {
            started_at_ms,
            finished_at_ms,
            elapsed_ns,
        },
        root,
    }))
}

/// Forward a cancellation to the owned processes. A witnessed group signal
/// causes forwarding only to selected members outside the group; current
/// membership does not establish actual delivery, and the root is skipped in
/// this branch. A stopped member acts on it only once continued, even if the
/// observer's sentinel remains stopped.
fn forward(tree: &mut Tree, signal: i32, group: Option<libc::pid_t>, notify: Option<&OwnedFd>) {
    match group {
        Some(group) => tree.forward_outside_group(signal, group),
        None => tree.forward(signal),
    }
    if signal != libc::SIGKILL {
        tree.forward(libc::SIGCONT);
    }
    if let Some(fd) = notify {
        let _ = launch::write_all(fd.as_raw_fd(), &[signal as u8]);
    }
}
