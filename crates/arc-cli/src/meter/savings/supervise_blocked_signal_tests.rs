//! Controlled inherited-mask launch interleavings with an external watchdog.
use super::*;

fn fixture_fd(name: &str) -> OwnedFd {
    let fd = child_fd(name);
    // The hook is needed across fork, but must not leak into the workload.
    assert_eq!(
        unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) },
        0
    );
    fd
}

fn observer() {
    let home = std::env::var_os(HOME_DIR).unwrap();
    let marker = Path::new(&home).join("started");
    let cancelled = Path::new(&home).join("cancelled");
    let mut signals: libc::sigset_t = unsafe { std::mem::zeroed() };
    let mut old: libc::sigset_t = unsafe { std::mem::zeroed() };
    unsafe {
        libc::sigemptyset(&mut signals);
        libc::sigaddset(&mut signals, libc::SIGINT);
        assert_eq!(
            libc::pthread_sigmask(libc::SIG_BLOCK, &signals, &mut old),
            0
        );
    }
    let observer = Supervisor::install().unwrap();
    let cancel_read = fixture_fd("CANCEL_READ");
    let hooks = Hooks {
        close_in_supervisor: vec![cancel_read.as_raw_fd()],
        before_sentinel: Some((fixture_fd("SUP_NOTIFY"), fixture_fd("SUP_HOLD"))),
        before_go: Some((fixture_fd("GO_NOTIFY"), fixture_fd("GO_HOLD"))),
        before_exec: Some((fixture_fd("EXEC_NOTIFY"), fixture_fd("EXEC_HOLD"))),
        before_forward: Some((fixture_fd("FWD_NOTIFY"), fixture_fd("FWD_HOLD"))),
        ..Hooks::default()
    };
    // Only this observer thread unblocks SIGINT. A synchronous raise lets the
    // external controller verify publication before releasing the exec gate.
    let signal_thread = std::thread::spawn(move || {
        read_exact(&cancel_read, &mut [0]);
        assert_eq!(
            unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, &signals, std::ptr::null_mut()) },
            0
        );
        assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
        fs::write(cancelled, b"published").unwrap();
    });
    let result = observer
        .run_with(Path::new("/bin/sh"), &shell_args(&marker), hooks)
        .unwrap();
    signal_thread.join().unwrap();
    unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &old, std::ptr::null_mut()) };
    assert!(matches!(
        result,
        Run::Reaped {
            cancelled: Some(libc::SIGINT),
            ..
        }
    ));
    assert!(
        !marker.exists(),
        "the workload executed after cancellation was recorded"
    );
}

pub(super) fn run(test: &str) {
    run_case(test, false);
}

fn run_case(test: &str, trigger_watchdog: bool) {
    if std::env::var(CASE).ok().as_deref() == Some("blocked") {
        return observer();
    }
    let home = Scratch::new();
    let mut unrelated = if trigger_watchdog {
        let mut process = Command::new("/bin/sleep");
        process
            .env_clear()
            .env("HOME", &home.0)
            .env("PATH", "/usr/bin:/bin")
            .arg("300")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(ChildGuard(process.spawn().unwrap(), true))
    } else {
        None
    };
    let unrelated_identity = unrelated
        .as_ref()
        .map(|child| ProcessIdentity::capture(child.0.id()).unwrap());
    let (sup_notify_read, sup_notify_write) = launch::pipe().unwrap();
    let (sup_hold_read, sup_hold_write) = launch::pipe().unwrap();
    let (go_notify_read, go_notify_write) = launch::pipe().unwrap();
    let (go_hold_read, go_hold_write) = launch::pipe().unwrap();
    let (exec_notify_read, exec_notify_write) = launch::pipe().unwrap();
    let (exec_hold_read, exec_hold_write) = launch::pipe().unwrap();
    let (fwd_notify_read, fwd_notify_write) = launch::pipe().unwrap();
    let (fwd_hold_read, fwd_hold_write) = launch::pipe().unwrap();
    let (cancel_read, cancel_write) = launch::pipe().unwrap();
    let passed = [
        ("SUP_NOTIFY", &sup_notify_write),
        ("SUP_HOLD", &sup_hold_read),
        ("GO_NOTIFY", &go_notify_write),
        ("GO_HOLD", &go_hold_read),
        ("EXEC_NOTIFY", &exec_notify_write),
        ("EXEC_HOLD", &exec_hold_read),
        ("FWD_NOTIFY", &fwd_notify_write),
        ("FWD_HOLD", &fwd_hold_read),
        ("CANCEL_READ", &cancel_read),
    ];
    let mut process = command("blocked", test, &home.0, &[]);
    let fds: Vec<_> = passed.iter().map(|(_, fd)| fd.as_raw_fd()).collect();
    for (name, fd) in passed {
        process.env(name, fd.as_raw_fd().to_string());
    }
    // Clear CLOEXEC only in the forked child. Concurrent fixtures never
    // inherit a controller endpoint through a parent-side descriptor flag.
    unsafe {
        process.pre_exec(move || {
            for fd in &fds {
                if libc::fcntl(*fd, libc::F_SETFD, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    let mut child = ChildGuard(process.spawn().unwrap(), true);
    drop((
        sup_notify_write,
        sup_hold_read,
        go_notify_write,
        go_hold_read,
        exec_notify_write,
        exec_hold_read,
        fwd_notify_write,
        fwd_hold_read,
        cancel_read,
    ));
    // The controller survives the observer watchdog. Guard each verified
    // identity before releasing the barrier that lets it create more work.
    let supervisor = IdentityGuard(ProcessIdentity::capture(read_pid(&sup_notify_read)).unwrap());
    assert_eq!(probe_live(&supervisor.0), IdentityStatus::VerifiedMatch);
    release(&sup_hold_write);
    let root = IdentityGuard(ProcessIdentity::capture(read_pid(&go_notify_read)).unwrap());
    assert_eq!(probe_live(&root.0), IdentityStatus::VerifiedMatch);
    let mut children = [0i32; 16];
    let count = unsafe {
        libc::proc_listchildpids(
            supervisor.0.pid as i32,
            children.as_mut_ptr().cast(),
            std::mem::size_of_val(&children) as i32,
        )
    };
    assert!(count >= 2 && count < children.len() as i32);
    let sentinel = IdentityGuard(
        children[..count as usize]
            .iter()
            .copied()
            .find(|pid| *pid > 0 && *pid as u32 != root.0.pid)
            .map(|pid| ProcessIdentity::capture(pid as u32).unwrap())
            .expect("sentinel was not observed"),
    );
    assert_eq!(probe_live(&sentinel.0), IdentityStatus::VerifiedMatch);
    let kq = unsafe { libc::kqueue() };
    assert!(kq >= 0);
    let kq = unsafe { OwnedFd::from_raw_fd(kq) };
    let change = libc::kevent {
        ident: root.0.pid as _,
        filter: libc::EVFILT_PROC,
        flags: libc::EV_ADD | libc::EV_ENABLE | libc::EV_ONESHOT,
        fflags: libc::NOTE_EXIT,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    assert_eq!(
        unsafe {
            libc::kevent(
                kq.as_raw_fd(),
                &change,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
            )
        },
        0
    );
    release(&go_hold_write);
    read_exact(&exec_notify_read, &mut [0]);
    read_exact(&fwd_notify_read, &mut [0]);
    if trigger_watchdog {
        let identities = [supervisor.0.clone(), root.0.clone(), sentinel.0.clone()];
        // Exactly the ChildGuard drop used on timeout, with before_forward
        // still held. IdentityGuard drops are the outer cleanup on unwind.
        drop(child);
        assert_eq!(
            probe_live(&supervisor.0),
            IdentityStatus::VerifiedMatch,
            "the held supervisor must survive observer-only watchdog cleanup"
        );
        drop(root);
        drop(sentinel);
        drop(supervisor);
        for identity in &identities {
            wait_gone(identity);
        }
        assert_eq!(
            probe_live(unrelated_identity.as_ref().unwrap()),
            IdentityStatus::VerifiedMatch
        );
        let unrelated = unrelated.as_mut().unwrap();
        if let Some(status) = unrelated.0.try_wait().unwrap() {
            unrelated.1 = false;
            panic!("unrelated fixture exited: {status}");
        }
        assert!(!home.0.join("started").exists());
        return;
    }
    release(&cancel_write);
    let deadline = Instant::now() + Duration::from_secs(60);
    while !home.0.join("cancelled").exists() {
        assert!(Instant::now() < deadline, "cancellation was not published");
        if let Some(status) = child.0.try_wait().unwrap() {
            child.1 = false;
            panic!("observer exited before publication: {status}");
        }
        std::thread::yield_now();
    }
    release(&exec_hold_write);
    let timeout = libc::timespec {
        tv_sec: 60,
        tv_nsec: 0,
    };
    let mut event: libc::kevent = unsafe { std::mem::zeroed() };
    assert_eq!(
        unsafe { libc::kevent(kq.as_raw_fd(), std::ptr::null(), 0, &mut event, 1, &timeout) },
        1
    );
    release(&fwd_hold_write);
    assert!(
        wait_child(&mut child).success(),
        "blocked-signal launch boundary failed"
    );
}

#[test]
fn watchdog_cleanup_guards_held_supervisor_root_and_sentinel() {
    let test = "meter::savings::supervise::interleavings_tests::blocked_signal_tests::watchdog_cleanup_guards_held_supervisor_root_and_sentinel";
    run_case(test, true);
}
