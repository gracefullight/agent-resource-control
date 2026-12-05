//! Count delivered foreground signals across a controlled observer handoff.
use super::*;

const CONTROL: &str = "ARC_SAVINGS_SIGNAL_CONTROL";

const WORKLOAD: &str = r#"
import os, signal, sys
home = sys.argv[1]
def caught(number, _frame):
    with open(os.path.join(home, 'signals'), 'a') as out:
        out.write(str(number) + '\n')
    if os.environ.get('ARC_SAVINGS_MOVE_ON_SIGNAL') == '1' and os.getpgrp() != os.getpid():
        os.setpgid(0, 0)
        with open(os.path.join(home, 'moved'), 'w') as out:
            out.write(str(os.getpgrp()))
signal.signal(signal.SIGINT, caught)
signal.signal(signal.SIGQUIT, caught)
with open(os.path.join(home, 'ready.tmp'), 'w') as out:
    out.write('%d %d %d' % (os.getpid(), os.getpgrp(), os.tcgetpgrp(0)))
os.replace(os.path.join(home, 'ready.tmp'), os.path.join(home, 'ready'))
os.read(int(os.environ['ARC_SAVINGS_SIGNAL_CONTROL']), 1)
"#;

fn observer() {
    let notify = child_fd("SIGNAL_NOTIFY");
    let hold = child_fd("SIGNAL_HOLD");
    signals::set_test_pause(notify.as_raw_fd(), hold.as_raw_fd());
    let hooks = Hooks {
        before_sentinel: Some((child_fd("SUP_NOTIFY"), child_fd("SUP_HOLD"))),
        forwarded: Some(child_fd("FORWARD_NOTIFY")),
        witnessed: Some(child_fd("WITNESS_NOTIFY")),
        forwarding_kind: Some(child_fd("FORWARD_KIND")),
        ..Hooks::default()
    };
    let home = std::env::var_os(HOME_DIR).unwrap();
    let args = vec!["python3".into(), "-c".into(), WORKLOAD.into(), home];
    let supervisor = Supervisor::install().unwrap();
    let result = supervisor
        .run_with(Path::new("/usr/bin/python3"), &args, hooks)
        .unwrap();
    assert!(matches!(
        result,
        Run::Reaped {
            cancelled: Some(_),
            ..
        }
    ));
}

fn spawn_foreground(
    test: &str,
    home: &Path,
    fds: &[(&str, &OwnedFd)],
    move_on_signal: bool,
) -> (ChildGuard, OwnedFd) {
    let (mut master, mut slave) = (-1, -1);
    assert_eq!(
        unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        0
    );
    let master = unsafe { OwnedFd::from_raw_fd(master) };
    let slave = unsafe { OwnedFd::from_raw_fd(slave) };
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env(HOME_DIR, home)
        .env(CASE, "foreground-signal")
        .env(
            "ARC_SAVINGS_MOVE_ON_SIGNAL",
            if move_on_signal { "1" } else { "0" },
        )
        .args(["--exact", test, "--nocapture"])
        .stdin(Stdio::from(slave))
        .stdout(Stdio::null());
    for (name, fd) in fds {
        inherited(fd);
        cmd.env(name, fd.as_raw_fd().to_string());
    }
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        cmd.env("LLVM_PROFILE_FILE", profile);
    }
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0
                || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0
                || libc::tcsetpgrp(0, libc::getpgrp()) < 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    (ChildGuard(cmd.spawn().unwrap(), true), master)
}

fn read_ready(path: &Path) -> [u32; 3] {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Ok(text) = fs::read_to_string(path) {
            let fields = text
                .split_whitespace()
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>();
            if let Ok(fields) = fields {
                if let Ok(ready) = <[u32; 3]>::try_from(fields) {
                    return ready;
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "workload did not report terminal state"
        );
        std::thread::yield_now();
    }
}

fn wait_for_signals(path: &Path, signal: i32, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if fs::read_to_string(path).is_ok_and(|text| text == format!("{signal}\n").repeat(count)) {
            return;
        }
        assert!(Instant::now() < deadline, "group signal was not handled");
        std::thread::yield_now();
    }
}

fn run(test: &str, signal: i32, groups: &[bool]) {
    run_with_move(test, signal, groups, false);
}

fn run_with_move(test: &str, signal: i32, groups: &[bool], move_on_signal: bool) {
    if std::env::var(CASE).ok().as_deref() == Some("foreground-signal") {
        observer();
        return;
    }
    let home = Scratch::new();
    let (sup_notify_read, sup_notify_write) = launch::pipe().unwrap();
    let (sup_hold_read, sup_hold_write) = launch::pipe().unwrap();
    let (notify_read, notify_write) = launch::pipe().unwrap();
    let (hold_read, hold_write) = launch::pipe().unwrap();
    let (forward_read, forward_write) = launch::pipe().unwrap();
    let (witness_read, witness_write) = launch::pipe().unwrap();
    let (kind_read, kind_write) = launch::pipe().unwrap();
    let (control_read, control_write) = launch::pipe().unwrap();
    let (mut child, _master) = spawn_foreground(
        test,
        &home.0,
        &[
            ("SUP_NOTIFY", &sup_notify_write),
            ("SUP_HOLD", &sup_hold_read),
            ("SIGNAL_NOTIFY", &notify_write),
            ("SIGNAL_HOLD", &hold_read),
            ("FORWARD_NOTIFY", &forward_write),
            ("WITNESS_NOTIFY", &witness_write),
            ("FORWARD_KIND", &kind_write),
            (CONTROL, &control_read),
        ],
        move_on_signal,
    );
    drop((
        sup_notify_write,
        sup_hold_read,
        notify_write,
        hold_read,
        forward_write,
        witness_write,
        kind_write,
        control_read,
    ));
    let supervisor = IdentityGuard(ProcessIdentity::capture(read_pid(&sup_notify_read)).unwrap());
    release(&sup_hold_write);
    let [root_pid, root_group, foreground] = read_ready(&home.0.join("ready"));
    let root = IdentityGuard(ProcessIdentity::capture(root_pid).unwrap());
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
    let observer_pid = child.0.id();
    assert_eq!((root_group, foreground), (observer_pid, observer_pid));
    let mut group_count = 0;
    // Send a second signal while the observer's first handler is held. The
    // witness pipe establishes each sentinel observation before publication;
    // the workload's file separately establishes each direct group delivery.
    for (index, &group) in groups.iter().enumerate() {
        let target = if group {
            -(observer_pid as i32)
        } else {
            observer_pid as i32
        };
        assert_eq!(unsafe { libc::kill(target, signal) }, 0);
        if index == 0 {
            read_exact(&notify_read, &mut [0]);
        }
        if group {
            group_count += 1;
            let mut witnessed = [0];
            read_exact(&witness_read, &mut witnessed);
            assert_eq!(i32::from(witnessed[0]), signal);
            wait_for_signals(&home.0.join("signals"), signal, group_count);
            if move_on_signal {
                let deadline = Instant::now() + Duration::from_secs(60);
                while !home.0.join("moved").exists() {
                    assert!(Instant::now() < deadline, "root did not change group");
                    std::thread::yield_now();
                }
                assert_eq!(unsafe { libc::getpgid(root_pid as i32) }, root_pid as i32);
            }
        }
    }
    let mut classifications = Vec::new();
    for index in 0..groups.len() {
        if index > 0 {
            read_exact(&notify_read, &mut [0]);
        }
        release(&hold_write);
        let mut forwarded = [0];
        let mut kind = [0];
        read_exact(&forward_read, &mut forwarded);
        read_exact(&kind_read, &mut kind);
        assert_eq!(i32::from(forwarded[0]), signal);
        classifications.push(kind[0] != 0);
    }
    release(&control_write);
    assert!(wait_child(&mut child).success());
    assert_eq!(
        fs::read_to_string(home.0.join("signals")).unwrap(),
        format!("{signal}\n").repeat(groups.len())
    );
    assert_eq!(classifications, groups, "each observer delivery's source");
    wait_gone(&root.0);
    wait_gone(&sentinel.0);
    wait_gone(&supervisor.0);
}

#[test]
fn observer_only_sigint_reaches_foreground_once() {
    run("meter::savings::supervise::interleavings_tests::foreground_signal_tests::observer_only_sigint_reaches_foreground_once", libc::SIGINT, &[false]);
}

#[test]
fn foreground_group_sigint_reaches_workload_once() {
    run("meter::savings::supervise::interleavings_tests::foreground_signal_tests::foreground_group_sigint_reaches_workload_once", libc::SIGINT, &[true]);
}

#[test]
fn observer_only_sigquit_reaches_foreground_once() {
    run("meter::savings::supervise::interleavings_tests::foreground_signal_tests::observer_only_sigquit_reaches_foreground_once", libc::SIGQUIT, &[false]);
}

#[test]
fn foreground_group_sigquit_reaches_workload_once() {
    run("meter::savings::supervise::interleavings_tests::foreground_signal_tests::foreground_group_sigquit_reaches_workload_once", libc::SIGQUIT, &[true]);
}

#[test]
fn group_then_observer_sigint_preserves_each_delivery() {
    run("meter::savings::supervise::interleavings_tests::foreground_signal_tests::group_then_observer_sigint_preserves_each_delivery", libc::SIGINT, &[true, false]);
}

#[test]
fn group_then_observer_sigquit_preserves_each_delivery() {
    run("meter::savings::supervise::interleavings_tests::foreground_signal_tests::group_then_observer_sigquit_preserves_each_delivery", libc::SIGQUIT, &[true, false]);
}

#[test]
fn root_leaving_group_after_delivery_does_not_receive_a_duplicate() {
    run_with_move("meter::savings::supervise::interleavings_tests::foreground_signal_tests::root_leaving_group_after_delivery_does_not_receive_a_duplicate", libc::SIGINT, &[true], true);
}

/// Exercise the host primitive as a candidate, without adopting it as the
/// production launch protocol. A stop before user space is not an atomic
/// cancellation-versus-first-instruction boundary after SIGCONT.
#[test]
fn suspended_spawn_candidate_preserves_mask_terminal_and_cancel_before_resume() {
    let test = "meter::savings::supervise::interleavings_tests::foreground_signal_tests::suspended_spawn_candidate_preserves_mask_terminal_and_cancel_before_resume";
    if std::env::var(CASE).ok().as_deref() != Some("foreground-signal") {
        let home = Scratch::new();
        let (mut child, _master) = spawn_foreground(test, &home.0, &[], false);
        assert!(wait_child(&mut child).success());
        return;
    }

    use std::ffi::CString;
    struct Spawned(libc::pid_t, bool);
    impl Drop for Spawned {
        fn drop(&mut self) {
            if self.1 {
                unsafe {
                    libc::kill(self.0, libc::SIGKILL);
                    libc::waitpid(self.0, std::ptr::null_mut(), 0);
                }
            }
        }
    }
    fn event(child: &mut Spawned, stopped: bool) -> i32 {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let mut status = 0;
            let result =
                unsafe { libc::waitpid(child.0, &mut status, libc::WNOHANG | libc::WUNTRACED) };
            assert!(
                result >= 0,
                "waitpid failed: {}",
                std::io::Error::last_os_error()
            );
            if result == child.0 {
                if !stopped && (libc::WIFEXITED(status) || libc::WIFSIGNALED(status)) {
                    child.1 = false;
                }
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "spawned child did not change state"
            );
            std::thread::yield_now();
        }
    }
    let home = std::path::PathBuf::from(std::env::var_os(HOME_DIR).unwrap());
    let script = CString::new(
        "open(__import__('sys').argv[1], 'a').write('started\\n')\nimport os,signal,sys\nm=signal.pthread_sigmask(signal.SIG_BLOCK, [])\nwith open(sys.argv[1], 'a') as f: f.write('%d %d %d %d %d\\n' % (os.getsid(0), os.getpgrp(), os.tcgetpgrp(0), signal.SIGINT in m, signal.getsignal(signal.SIGUSR1) == signal.SIG_IGN))\nsys.exit(17)\n",
    ).unwrap();
    let program = CString::new("/usr/bin/python3").unwrap();
    let arg0 = CString::new("python3").unwrap();
    let arg1 = CString::new("-c").unwrap();
    let environment = [
        CString::new(format!("HOME={}", home.display())).unwrap(),
        CString::new("PATH=/usr/bin:/bin").unwrap(),
    ];
    let envp = [
        environment[0].as_ptr() as *mut _,
        environment[1].as_ptr() as *mut _,
        std::ptr::null_mut(),
    ];
    let previous = unsafe { libc::signal(libc::SIGUSR1, libc::SIG_IGN) };
    assert_ne!(previous, libc::SIG_ERR);
    let mut blocked: libc::sigset_t = unsafe { std::mem::zeroed() };
    let mut original_mask: libc::sigset_t = unsafe { std::mem::zeroed() };
    let mut inherited_mask: libc::sigset_t = unsafe { std::mem::zeroed() };
    unsafe {
        libc::sigemptyset(&mut blocked);
        libc::sigaddset(&mut blocked, libc::SIGINT);
        assert_eq!(
            libc::pthread_sigmask(libc::SIG_BLOCK, &blocked, &mut original_mask),
            0
        );
        assert_eq!(
            libc::pthread_sigmask(libc::SIG_SETMASK, std::ptr::null(), &mut inherited_mask),
            0
        );
    }
    let spawn = |marker: &Path| {
        let marker = CString::new(marker.as_os_str().as_encoded_bytes()).unwrap();
        let argv = [
            arg0.as_ptr() as *mut _,
            arg1.as_ptr() as *mut _,
            script.as_ptr() as *mut _,
            marker.as_ptr() as *mut _,
            std::ptr::null_mut(),
        ];
        let mut attr: libc::posix_spawnattr_t = std::ptr::null_mut();
        unsafe {
            assert_eq!(libc::posix_spawnattr_init(&mut attr), 0);
            assert_eq!(
                libc::posix_spawnattr_setsigmask(&mut attr, &inherited_mask),
                0
            );
            assert_eq!(
                libc::posix_spawnattr_setflags(
                    &mut attr,
                    (libc::POSIX_SPAWN_START_SUSPENDED | libc::POSIX_SPAWN_SETSIGMASK) as i16
                ),
                0
            );
        }
        let mut pid = 0;
        let result = unsafe {
            libc::posix_spawn(
                &mut pid,
                program.as_ptr(),
                std::ptr::null(),
                &attr,
                argv.as_ptr(),
                envp.as_ptr(),
            )
        };
        unsafe { libc::posix_spawnattr_destroy(&mut attr) };
        assert_eq!(result, 0, "posix_spawn: {result}");
        Spawned(pid, true)
    };
    let cancelled_marker = home.join("cancelled-spawn");
    let mut cancelled = spawn(&cancelled_marker);
    assert!(libc::WIFSTOPPED(event(&mut cancelled, true)));
    assert!(!cancelled_marker.exists());
    // Publish cancellation and terminate before permitting user-space entry.
    let published = std::sync::atomic::AtomicBool::new(false);
    published.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(published.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(unsafe { libc::kill(cancelled.0, libc::SIGINT) }, 0);
    assert_eq!(unsafe { libc::kill(cancelled.0, libc::SIGKILL) }, 0);
    let status = event(&mut cancelled, false);
    assert!(libc::WIFSIGNALED(status));
    assert_eq!(libc::WTERMSIG(status), libc::SIGKILL);
    assert!(!cancelled_marker.exists());

    let resumed_marker = home.join("resumed-spawn");
    let mut resumed = spawn(&resumed_marker);
    assert!(libc::WIFSTOPPED(event(&mut resumed, true)));
    assert!(!resumed_marker.exists());
    assert_eq!(unsafe { libc::kill(resumed.0, libc::SIGCONT) }, 0);
    let status = event(&mut resumed, false);
    assert!(libc::WIFEXITED(status));
    assert_eq!(libc::WEXITSTATUS(status), 17);
    let observer = std::process::id();
    assert_eq!(
        fs::read_to_string(resumed_marker).unwrap(),
        format!("started\n{observer} {observer} {observer} 1 1\n")
    );
    unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &original_mask, std::ptr::null_mut()) };
    unsafe { libc::signal(libc::SIGUSR1, previous) };
}
