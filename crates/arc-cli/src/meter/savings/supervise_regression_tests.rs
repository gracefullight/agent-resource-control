//! Isolated regressions for the observer's launch and timing boundaries.
use super::*;
use std::{
    fs,
    os::{fd::FromRawFd, unix::process::CommandExt},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const CASE: &str = "ARC_SAVINGS_SUPERVISOR_REGRESSION";
const HOME_DIR: &str = "ARC_SAVINGS_REGRESSION_HOME";

struct ChildGuard(std::process::Child, bool);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if self.1 {
            unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

struct Survivor(ProcessIdentity);
impl Drop for Survivor {
    fn drop(&mut self) {
        if arc_core::process_identity::probe_live(&self.0)
            == arc_core::process_identity::IdentityStatus::VerifiedMatch
        {
            unsafe { libc::kill(self.0.pid as i32, libc::SIGKILL) };
        }
    }
}

fn isolated(case: &str, test: &str) {
    let home = std::env::temp_dir().join(format!(
        "arc-observer-regression-{}",
        arc_core::process_identity::random_job_id().unwrap()
    ));
    fs::create_dir(&home).unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env(CASE, case)
        .env(HOME_DIR, &home)
        .process_group(0)
        .args(["--exact", test, "--nocapture"])
        .stdout(Stdio::null())
        .stdin(Stdio::null());
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    let mut child = ChildGuard(command.spawn().unwrap(), true);
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            child.1 = false;
            break status;
        }
        assert!(Instant::now() < deadline, "{case} timed out");
        std::thread::yield_now();
    };
    let _ = fs::remove_dir_all(home);
    assert!(status.success(), "{case} failed: {status}");
}

fn signal_child_and_wait(stage: &str, test: &str, f: impl FnOnce()) {
    if std::env::var(CASE).ok().as_deref() == Some(stage) {
        f();
    } else {
        isolated(stage, test);
    }
}

#[test]
fn inherited_ignored_sigchld_is_restored_and_observation_succeeds() {
    signal_child_and_wait(
        "sigchld",
        "meter::savings::supervise::regression_tests::inherited_ignored_sigchld_is_restored_and_observation_succeeds",
        || {
            unsafe { libc::signal(libc::SIGCHLD, libc::SIG_IGN) };
            let supervisor = Supervisor::install().unwrap();
            let run = supervisor.run(
                Path::new("/usr/bin/python3"),
                &["python3".into(), "-c".into(), "import signal,sys; sys.exit(signal.getsignal(signal.SIGCHLD) != signal.SIG_IGN)".into()],
            );
            drop(supervisor);
            let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { libc::sigaction(libc::SIGCHLD, std::ptr::null(), &mut action) }, 0);
            assert_eq!(action.sa_sigaction, libc::SIG_IGN);
            assert!(matches!(run, Ok(Run::Reaped { status, cancelled: None, .. }) if status.success()), "{run:?}");
        },
    );
}

#[test]
fn elapsed_interval_includes_post_spawn_setup() {
    signal_child_and_wait(
        "timing",
        "meter::savings::supervise::regression_tests::elapsed_interval_includes_post_spawn_setup",
        || {
            let supervisor = Supervisor::install().unwrap();
            let (notify_read, notify_write) = launch::pipe().unwrap();
            let (hold_read, hold_write) = launch::pipe().unwrap();
            let hooks = Hooks {
                before_go: Some((notify_write, hold_read)),
                ..Hooks::default()
            };
            let control = std::thread::spawn(move || {
                for _ in 0..4 {
                    launch::read_byte(notify_read.as_raw_fd()).unwrap().unwrap();
                }
                let until = Instant::now() + Duration::from_millis(100);
                while Instant::now() < until {
                    std::thread::yield_now();
                }
                launch::write_all(hold_write.as_raw_fd(), &[1]).unwrap();
            });
            let run = supervisor
                .run_with(Path::new("/usr/bin/true"), &["true".into()], hooks)
                .unwrap();
            control.join().unwrap();
            let Run::Reaped { timing, status, .. } = run else {
                panic!("missing observation")
            };
            assert!(status.success());
            assert!(
                timing.elapsed_ns >= 100_000_000,
                "post-spawn setup omitted: {timing:?}"
            );
        },
    );
}

#[test]
fn cancellation_reaches_exec_boundary_before_supervisor_forwarding() {
    signal_child_and_wait(
        "exec-boundary",
        "meter::savings::supervise::regression_tests::cancellation_reaches_exec_boundary_before_supervisor_forwarding",
        || {
            let marker = Path::new(&std::env::var_os(HOME_DIR).unwrap()).join("started");
            let supervisor = Supervisor::install().unwrap();
            let (pid_read, pid_write) = launch::pipe().unwrap();
            let (go_read, go_write) = launch::pipe().unwrap();
            let (exec_read, exec_write) = launch::pipe().unwrap();
            let (exec_hold_read, exec_hold_write) = launch::pipe().unwrap();
            let (forward_read, forward_write) = launch::pipe().unwrap();
            let (forward_hold_read, forward_hold_write) = launch::pipe().unwrap();
            let hooks = Hooks {
                before_go: Some((pid_write, go_read)),
                before_exec: Some((exec_write, exec_hold_read)),
                before_forward: Some((forward_write, forward_hold_read)),
                ..Hooks::default()
            };
            let control = std::thread::spawn(move || {
                let mut bytes = [0; 4];
                for byte in &mut bytes { *byte = launch::read_byte(pid_read.as_raw_fd()).unwrap().unwrap(); }
                let pid = u32::from_le_bytes(bytes);
                let kq = unsafe { libc::kqueue() };
                assert!(kq >= 0);
                let kq = unsafe { std::os::fd::OwnedFd::from_raw_fd(kq) };
                let change = libc::kevent {
                    ident: pid as _, filter: libc::EVFILT_PROC,
                    flags: libc::EV_ADD | libc::EV_ENABLE | libc::EV_ONESHOT,
                    fflags: libc::NOTE_EXIT, data: 0, udata: std::ptr::null_mut(),
                };
                assert_eq!(unsafe { libc::kevent(kq.as_raw_fd(), &change, 1, std::ptr::null_mut(), 0, std::ptr::null()) }, 0);
                launch::write_all(go_write.as_raw_fd(), &[1]).unwrap();
                launch::read_byte(exec_read.as_raw_fd()).unwrap().unwrap();
                launch::read_byte(forward_read.as_raw_fd()).unwrap().unwrap();
                assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
                launch::write_all(exec_hold_write.as_raw_fd(), &[1]).unwrap();
                // The supervisor is deliberately held, so the root reaches a
                // terminal state before forwarding can occur.
                let timeout = libc::timespec { tv_sec: 60, tv_nsec: 0 };
                let mut event: libc::kevent = unsafe { std::mem::zeroed() };
                assert_eq!(unsafe { libc::kevent(kq.as_raw_fd(), std::ptr::null(), 0, &mut event, 1, &timeout) }, 1, "root did not exit before forwarding");
                assert_ne!(event.fflags & libc::NOTE_EXIT, 0);
                launch::write_all(forward_hold_write.as_raw_fd(), &[1]).unwrap();
            });
            let args = vec!["sh".into(), "-c".into(), "printf started > \"$1\"".into(), "sh".into(), marker.as_os_str().to_owned()];
            let run = supervisor.run_with(Path::new("/bin/sh"), &args, hooks).unwrap();
            control.join().unwrap();
            assert!(matches!(run, Run::Reaped { cancelled: Some(libc::SIGINT), .. }));
            assert!(!marker.exists(), "the workload executed before cancellation was forwarded");
        },
    );
}

#[test]
fn cancellation_after_exit_drain_cleans_surviving_descendant() {
    signal_child_and_wait(
        "late-cancellation",
        "meter::savings::supervise::regression_tests::cancellation_after_exit_drain_cleans_surviving_descendant",
        || {
            let pidfile = Path::new(&std::env::var_os(HOME_DIR).unwrap()).join("survivor");
            let supervisor = Supervisor::install().unwrap();
            let (notify_read, notify_write) = launch::pipe().unwrap();
            let (hold_read, hold_write) = launch::pipe().unwrap();
            let hooks = Hooks { after_exit: Some((notify_write, hold_read)), ..Hooks::default() };
            let control = std::thread::spawn(move || {
                launch::read_byte(notify_read.as_raw_fd()).unwrap().unwrap();
                let pid = fs::read_to_string(pidfile).unwrap().trim().parse().unwrap();
                let survivor = Survivor(ProcessIdentity::capture(pid).unwrap());
                assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
                launch::write_all(hold_write.as_raw_fd(), &[1]).unwrap();
                survivor
            });
            let args = vec!["sh".into(), "-c".into(),
                "/bin/sleep 300 & printf '%s' \"$!\" > \"$1\"".into(), "sh".into(),
                Path::new(&std::env::var_os(HOME_DIR).unwrap()).join("survivor").into_os_string()];
            let run = supervisor.run_with(Path::new("/bin/sh"), &args, hooks).unwrap();
            let survivor = control.join().unwrap();
            assert!(matches!(run, Run::Reaped { cancelled: Some(libc::SIGINT), .. }));
            assert_ne!(arc_core::process_identity::probe_live(&survivor.0),
                arc_core::process_identity::IdentityStatus::VerifiedMatch,
                "late cancellation left a surviving descendant");
        },
    );
}

#[test]
fn successful_observation_preserves_a_background_descendant() {
    signal_child_and_wait(
        "successful-background",
        "meter::savings::supervise::regression_tests::successful_observation_preserves_a_background_descendant",
        || {
            let pidfile = Path::new(&std::env::var_os(HOME_DIR).unwrap()).join("background");
            let gate = Path::new(&std::env::var_os(HOME_DIR).unwrap()).join("release");
            let supervisor = Supervisor::install().unwrap();
            let parent = std::process::id();
            let control_pidfile = pidfile.clone();
            let control_gate = gate.clone();
            let control = std::thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(60);
                let pid = loop {
                    if let Some(pid) = fs::read_to_string(&control_pidfile).ok()
                        .and_then(|text| text.trim().parse().ok()) {
                        break pid;
                    }
                    assert!(Instant::now() < deadline, "background did not start");
                    std::thread::yield_now();
                };
                let survivor = Survivor(ProcessIdentity::capture(pid).unwrap());
                fs::write(control_gate, b"release").unwrap();
                survivor
            });
            let args = vec!["sh".into(), "-c".into(),
                "/bin/sleep 300 & printf '%s' \"$!\" > \"$1\"; while [ ! -e \"$2\" ]; do kill -0 \"$3\" 2>/dev/null || exit 70; done".into(), "sh".into(),
                pidfile.into_os_string(), gate.into_os_string(), parent.to_string().into()];
            let run = supervisor.run(Path::new("/bin/sh"), &args).unwrap();
            let survivor = control.join().unwrap();
            let live = arc_core::process_identity::probe_live(&survivor.0);
            assert!(matches!(run, Run::Reaped { status, cancelled: None, .. } if status.success()));
            assert_eq!(live, arc_core::process_identity::IdentityStatus::VerifiedMatch,
                "success should preserve the workload's background process");
        },
    );
}

#[test]
fn group_stop_before_sentinel_and_pid_only_resume_cancel_before_launch() {
    group_stop_before_sentinel(true, "meter::savings::supervise::regression_tests::group_stop_before_sentinel_and_pid_only_resume_cancel_before_launch");
}

#[test]
fn group_stop_before_sentinel_then_group_resume_starts_once() {
    group_stop_before_sentinel(false, "meter::savings::supervise::regression_tests::group_stop_before_sentinel_then_group_resume_starts_once");
}

fn group_stop_before_sentinel(cancel: bool, test: &str) {
    if std::env::var(CASE).ok().as_deref() == Some("pre-sentinel") {
        let read_fd: i32 = std::env::var("ARC_TEST_HOLD_FD").unwrap().parse().unwrap();
        let write_fd: i32 = std::env::var("ARC_TEST_NOTIFY_FD")
            .unwrap()
            .parse()
            .unwrap();
        let hooks = Hooks {
            before_sentinel: Some((
                unsafe { std::os::fd::OwnedFd::from_raw_fd(write_fd) },
                unsafe { std::os::fd::OwnedFd::from_raw_fd(read_fd) },
            )),
            ..Hooks::default()
        };
        let marker = Path::new(&std::env::var_os(HOME_DIR).unwrap()).join("started");
        let args = vec![
            "sh".into(),
            "-c".into(),
            "printf 'started\\n' >> \"$1\"".into(),
            "sh".into(),
            marker.into_os_string(),
        ];
        let supervisor = Supervisor::install().unwrap();
        let result = supervisor
            .run_with(Path::new("/bin/sh"), &args, hooks)
            .unwrap();
        if cancel {
            assert!(
                matches!(
                    result,
                    Run::NotStarted {
                        signal: libc::SIGTERM
                    }
                ),
                "{result:?}"
            );
        } else {
            assert!(
                matches!(result, Run::Reaped { status, cancelled: None, .. } if status.success()),
                "{result:?}"
            );
        }
        return;
    }
    let home = std::env::temp_dir().join(format!(
        "arc-pre-sentinel-{}",
        arc_core::process_identity::random_job_id().unwrap()
    ));
    fs::create_dir(&home).unwrap();
    let (notify_read, notify_write) = launch::pipe().unwrap();
    let (hold_read, hold_write) = launch::pipe().unwrap();
    for fd in [&notify_write, &hold_read] {
        assert_eq!(unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, 0) }, 0);
    }
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env(CASE, "pre-sentinel")
        .env(HOME_DIR, &home)
        .env("ARC_TEST_NOTIFY_FD", notify_write.as_raw_fd().to_string())
        .env("ARC_TEST_HOLD_FD", hold_read.as_raw_fd().to_string())
        .process_group(0)
        .args(["--exact", test, "--nocapture"])
        .stdout(Stdio::null())
        .stdin(Stdio::null());
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    let mut child = ChildGuard(command.spawn().unwrap(), true);
    drop(notify_write);
    drop(hold_read);
    let mut poll = libc::pollfd {
        fd: notify_read.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    assert!(
        unsafe { libc::poll(&mut poll, 1, 60_000) } > 0,
        "supervisor did not reach sentinel boundary"
    );
    let mut bytes = [0; 4];
    for byte in &mut bytes {
        *byte = launch::read_byte(notify_read.as_raw_fd()).unwrap().unwrap();
    }
    let supervisor = u32::from_le_bytes(bytes);
    let observer = child.0.id() as i32;
    assert_eq!(unsafe { libc::kill(-observer, libc::SIGSTOP) }, 0);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let mut status = 0;
        let result =
            unsafe { libc::waitpid(observer, &mut status, libc::WNOHANG | libc::WUNTRACED) };
        assert!(result >= 0);
        if result == observer {
            assert!(libc::WIFSTOPPED(status));
            break;
        }
        assert!(Instant::now() < deadline, "observer did not stop");
        std::thread::yield_now();
    }
    launch::write_all(hold_write.as_raw_fd(), &[1]).unwrap();
    let marker = home.join("started");
    let was_stopped = loop {
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of_val(&info) as i32;
        let n = unsafe {
            libc::proc_pidinfo(
                supervisor as i32,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            )
        };
        if n == size && info.pbi_status == libc::SSTOP {
            break true;
        }
        if marker.exists() {
            break false;
        }
        assert!(
            Instant::now() < deadline,
            "neither stop nor launch was observed"
        );
        std::thread::yield_now();
    };
    let started_while_stopped = marker.exists();
    if cancel {
        assert_eq!(unsafe { libc::kill(observer, libc::SIGTERM) }, 0);
        assert_eq!(unsafe { libc::kill(observer, libc::SIGCONT) }, 0);
    } else {
        assert_eq!(unsafe { libc::kill(-observer, libc::SIGCONT) }, 0);
    }
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            child.1 = false;
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "PID-only resume did not finish cancellation"
        );
        std::thread::yield_now();
    };
    let started = fs::read_to_string(&marker).ok();
    let _ = fs::remove_dir_all(home);
    assert!(
        was_stopped,
        "supervisor escaped the group stop before its sentinel joined"
    );
    assert!(
        !started_while_stopped,
        "workload started while its observer was stopped"
    );
    if cancel {
        assert!(started.is_none(), "cancelled workload started");
    } else {
        assert_eq!(
            started.as_deref(),
            Some("started\n"),
            "workload must start once"
        );
    }
    assert!(
        status.success(),
        "pre-sentinel cancellation failed: {status}"
    );
}
