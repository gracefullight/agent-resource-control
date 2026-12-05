//! Real foreground cancellation, including the separately managed ARC-on path.
use super::*;
#[path = "cancellation/orphan.rs"]
mod orphan;
#[path = "cancellation/stopped.rs"]
mod stopped;
#[path = "cancellation/terminal.rs"]
mod terminal;
use std::{
    os::{
        fd::{FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    process::{Child, ExitStatus},
};

struct Foreground {
    child: Child,
    _master: OwnedFd,
    reaped: bool,
}
impl Foreground {
    fn spawn(mut command: Command) -> Self {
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
        command.stdin(Stdio::from(slave));
        unsafe {
            command.pre_exec(|| {
                let core = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                if libc::setrlimit(libc::RLIMIT_CORE, &core) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::setsid() < 0
                    || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0
                    || libc::tcsetpgrp(0, libc::getpgrp()) < 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Self {
            child: command.spawn().unwrap(),
            _master: master,
            reaped: false,
        }
    }
    /// Observe termination without releasing the uniquely owned group ID.
    fn until_terminal(&self) {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            assert_eq!(
                unsafe {
                    libc::waitid(
                        libc::P_PID,
                        self.child.id(),
                        &mut info,
                        libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                    )
                },
                0
            );
            if [libc::CLD_EXITED, libc::CLD_KILLED, libc::CLD_DUMPED].contains(&info.si_code) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "foreground observer did not exit"
            );
            std::thread::yield_now();
        }
    }
    fn reap(&mut self) -> ExitStatus {
        let status = self.child.wait().unwrap();
        self.reaped = true;
        status
    }
}
impl Drop for Foreground {
    fn drop(&mut self) {
        if !self.reaped {
            // setsid established this group before the fixture could start.
            unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) };
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn wait_gone(identity: &ProcessIdentity) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while probe_live(identity) == IdentityStatus::VerifiedMatch {
        assert!(
            Instant::now() < deadline,
            "owned process {} survived cancellation",
            identity.pid
        );
        std::thread::yield_now();
    }
}

/// Wait for the first line of a marker file and capture that live process.
fn marked(path: &Path, label: &str) -> ProcessIdentity {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(pid) = fs::read_to_string(path)
            .ok()
            .and_then(|t| t.lines().next().and_then(|l| l.parse().ok()))
        {
            return ProcessIdentity::capture(pid).expect(label);
        }
        assert!(Instant::now() < deadline, "{label} did not start");
        std::thread::yield_now();
    }
}

// The background child ignores SIGINT and SIGQUIT before it reports itself,
// so it outlives both the cancelled workload and its foreground child. It also
// ignores the SIGHUP the fixture's session-leader observer causes on exit, so
// only the observer's own teardown can end it and its inheriting sleep.
const BACKGROUND: &str = "#!/bin/sh\ntrap '' INT QUIT HUP\nprintf '%s\\n' \"$$\" >> \"$FIXTURE_BACKGROUND\"\nwhile :; do /bin/sleep 300; done\n";
const FOREGROUND: &str = "#!/bin/sh\n\"$FIXTURE_CHILD\" &\nwhile [ ! -s \"$FIXTURE_BACKGROUND\" ]; do :; done\nprintf 'started %s\\n' \"$$\" >> \"$FIXTURE_MARKER\"\nwhile :; do /bin/sleep 300; done\n";

#[test]
fn foreground_target_and_group_signals_cancel_the_owned_tree_in_both_modes() {
    let _serial = crate::support::serial();
    let f = crate::runtime::Fixture::new();
    let script = f.root.join("cancellation-workload");
    let child = f.root.join("cancellation-background");
    for (path, text) in [(&script, FOREGROUND), (&child, BACKGROUND)] {
        fs::write(path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let mut daemon = f.spawn_isolated("");
    let db = rusqlite::Connection::open(&f.database).unwrap();
    let recorded = audit_count(&db);
    let mut unrelated = crate::runtime::child_watchdog::Owned::spawn(
        Command::new("/bin/sleep")
            .env_clear()
            .env("HOME", f.root.join("home"))
            .arg("300")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )
    .unwrap();
    for mode in ["off", "on"] {
        for group_signal in [false, true] {
            for signal in [libc::SIGINT, libc::SIGQUIT] {
                let before = starts(&f).len();
                let case = format!("foreground-{mode}-{group_signal}-{signal}");
                let stderr = f.root.join(format!("{case}.err"));
                let background = f.root.join(format!("{case}.background"));
                let mut command = cli(&f);
                command
                    .args([
                        "meter",
                        "savings",
                        "observe",
                        "--mode",
                        mode,
                        "--scope",
                        "fixture-scope",
                        "--",
                    ])
                    .arg(&script)
                    .env("FIXTURE_MARKER", f.root.join("starts"))
                    .env("FIXTURE_CHILD", &child)
                    .env("FIXTURE_BACKGROUND", &background)
                    .stdout(Stdio::null())
                    .stderr(fs::File::create(&stderr).unwrap());
                let mut observer = Foreground::spawn(command);
                let observer_pid = observer.child.id() as i32;
                // Guard every captured process by identity, independently of
                // the observer's group, before any assertion can fail.
                let mut guard = Workload {
                    gate: None,
                    identity: None,
                    others: Vec::new(),
                };
                let deadline = Instant::now() + Duration::from_secs(60);
                let root = loop {
                    if let Some(pid) = starts(&f).get(before) {
                        if let Ok(id) = ProcessIdentity::capture(*pid) {
                            break id;
                        }
                    }
                    assert!(
                        Instant::now() < deadline,
                        "foreground workload did not start"
                    );
                    std::thread::yield_now();
                };
                guard.identity = Some(root.clone());
                let ignoring = marked(&background, "background child");
                guard.others.push(ignoring.clone());
                let inheriting = loop {
                    if let Some(process) = arc_platform::process_tree::read_tree(&ignoring)
                        .into_iter()
                        .find(|p| p.parent_pid == ignoring.pid)
                    {
                        break process.identity;
                    }
                    assert!(Instant::now() < deadline, "background sleep did not start");
                    std::thread::yield_now();
                };
                guard.others.push(inheriting.clone());
                let descendant = loop {
                    if let Some(process) = arc_platform::process_tree::read_tree(&root)
                        .into_iter()
                        .find(|p| p.parent_pid == root.pid && p.identity.pid != ignoring.pid)
                    {
                        break process.identity;
                    }
                    assert!(Instant::now() < deadline, "foreground sleep did not start");
                    std::thread::yield_now();
                };
                guard.others.push(descendant.clone());
                // The workload retains the observer's session and group.
                let session = unsafe { libc::getsid(root.pid as i32) };
                assert_eq!(session, unsafe { libc::getsid(observer_pid) });
                assert_eq!(unsafe { libc::getpgid(root.pid as i32) }, observer_pid);
                for process in [&root, &ignoring, &inheriting, &descendant] {
                    assert_eq!(unsafe { libc::getsid(process.pid as i32) }, session);
                }
                // No wait for the observer's own enumeration: a group signal
                // can end the workload before the observer reads its tree.
                let target = if group_signal {
                    -observer_pid
                } else {
                    observer_pid
                };
                assert_eq!(unsafe { libc::kill(target, signal) }, 0);
                observer.until_terminal();
                wait_gone(&root);
                wait_gone(&descendant);
                wait_gone(&ignoring);
                wait_gone(&inheriting);
                assert!(
                    unrelated.child.try_wait().unwrap().is_none(),
                    "unrelated process received the cancellation"
                );
                assert_eq!(observer.reap().signal(), Some(signal));
                let text = fs::read_to_string(stderr).unwrap();
                assert!(text.contains("SAVINGS_CANCELLED"), "{text}");
                assert!(!text.contains("ARC savings observation:"), "{text}");
                assert_eq!(audit_count(&db), recorded);
                assert_eq!(starts(&f).len(), before + 1, "workload must start once");
                drop(guard);
            }
        }
    }
    drop(unrelated);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}

fn run_stopped(identity: &ProcessIdentity) -> bool {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as i32;
    let written = unsafe {
        libc::proc_pidinfo(
            identity.pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    assert_eq!(written, size, "workload {} disappeared", identity.pid);
    info.pbi_status == libc::SSTOP
}

/// A stop and continue of a noninteractive observer's process group reach
/// the workload in both modes, including ARC's separately grouped child;
/// the run is then recorded once with its own outcome.
#[test]
fn observer_group_stop_and_continue_reach_the_noninteractive_workload() {
    let _serial = crate::support::serial();
    let f = crate::runtime::Fixture::new();
    let script = f.root.join("group-stop-workload");
    fs::write(&script, SCRIPT).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let mut daemon = f.spawn_isolated("");
    for mode in ["off", "on"] {
        let before = starts(&f).len();
        let (mut observer, workload, stderr) = gated(&f, &script, mode, &format!("stop-{mode}"));
        let mut workload = Some(workload);
        let root = workload.as_ref().unwrap().identity.clone().unwrap();
        // The watchdog spawn gives the observer its own process group.
        let group = observer.child.id() as i32;
        assert_eq!(unsafe { libc::getpgid(group) }, group);
        assert_eq!(unsafe { libc::getsid(root.pid as i32) }, unsafe {
            libc::getsid(group)
        });
        if mode == "off" {
            assert_eq!(unsafe { libc::getpgid(root.pid as i32) }, group);
        }
        assert!(!run_stopped(&root));
        assert_eq!(unsafe { libc::kill(-group, libc::SIGSTOP) }, 0);
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let mut status = 0;
            let result =
                unsafe { libc::waitpid(group, &mut status, libc::WUNTRACED | libc::WNOHANG) };
            assert!(result >= 0);
            if result > 0 {
                assert!(libc::WIFSTOPPED(status));
                break;
            }
            assert!(Instant::now() < deadline, "observer did not stop: {mode}");
            std::thread::yield_now();
        }
        while !run_stopped(&root) {
            assert!(Instant::now() < deadline, "workload did not stop: {mode}");
            std::thread::yield_now();
        }
        assert_eq!(unsafe { libc::kill(-group, libc::SIGCONT) }, 0);
        while run_stopped(&root) {
            assert!(
                Instant::now() < deadline,
                "workload did not continue: {mode}"
            );
            std::thread::yield_now();
        }
        fs::write(
            workload.as_ref().unwrap().gate.as_ref().unwrap(),
            b"release",
        )
        .unwrap();
        let status =
            wait_guarded(&mut observer, &mut workload, "group-stopped observation").unwrap();
        assert!(status.success(), "{mode}: {status:?}");
        drop(workload);
        let observation = parse_observation(&fs::read(stderr).unwrap());
        assert_eq!(
            observation.outcome,
            arc_ipc::meter::TerminalOutcome::Exited { code: 0 }
        );
        assert_eq!(starts(&f).len(), before + 1, "workload must start once");
    }
    daemon.stop(libc::SIGTERM);
    f.report();
}

#[test]
fn detached_descendant_guard_cleans_up_on_unwind_and_watchdog_callback() {
    let _serial = crate::support::serial();
    let f = crate::runtime::Fixture::new();
    let script = f.root.join("guarded-workload");
    fs::write(&script, "#!/bin/sh\n/usr/bin/python3 -c 'import os; os.setsid(); os.execv(\"/bin/sleep\", [\"sleep\", \"300\"])' &\nkid=$!\nprintf 'started %s\\n' \"$$\" >> \"$FIXTURE_MARKER\"\nwhile [ ! -e \"$FIXTURE_GATE\" ]; do kill -0 \"$FIXTURE_OWNER\" 2>/dev/null || break; done\nkill \"$kid\" 2>/dev/null; wait \"$kid\" 2>/dev/null\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let mut daemon = f.spawn_isolated("");
    for failure in ["unwind", "watchdog"] {
        let (mut observer, workload, _) = gated(&f, &script, "on", &format!("{failure}-gate"));
        let identity = workload.identity.clone().unwrap();
        // ARC's noninteractive wrapper gives its child a separate group.
        assert_ne!(unsafe { libc::getpgid(identity.pid as i32) }, unsafe {
            libc::getpgid(observer.child.id() as i32)
        });
        let deadline = Instant::now() + Duration::from_secs(60);
        let descendant = loop {
            if let Some(process) = arc_platform::process_tree::read_tree(&identity)
                .into_iter()
                .find(|p| p.parent_pid == identity.pid)
            {
                break process.identity;
            }
            assert!(
                Instant::now() < deadline,
                "guarded descendant did not start"
            );
            std::thread::yield_now();
        };
        while unsafe { libc::getpgid(descendant.pid as i32) } != descendant.pid as i32 {
            assert!(Instant::now() < deadline, "descendant did not detach");
            std::thread::yield_now();
        }
        let mut workload = workload;
        workload.others.push(descendant.clone());
        if failure == "unwind" {
            // Orphan the separately grouped descendant first, so only its own
            // captured identity can still reach it.
            unsafe { libc::kill(identity.pid as i32, libc::SIGKILL) };
            wait_gone(&identity);
            assert_eq!(probe_live(&descendant), IdentityStatus::VerifiedMatch);
            assert_ne!(unsafe { libc::getpgid(descendant.pid as i32) }, unsafe {
                libc::getpgid(observer.child.id() as i32)
            });
            let unwind = std::panic::catch_unwind(|| {
                let _guard = workload;
                panic!("exercise fixture cleanup on unwind");
            });
            assert!(unwind.is_err());
        } else {
            // Exercise the callback used by the 60-second watchdog directly,
            // without waiting out the real deadline in every workspace run.
            let mut workload = Some(workload);
            cleanup_watchdog_workload(&mut workload);
            assert!(workload.is_none());
        }
        wait_gone(&identity);
        wait_gone(&descendant);
        let _ = observer.wait("failed-path observer").unwrap();
    }
    daemon.stop(libc::SIGTERM);
    f.report();
}

#[test]
fn observed_workload_preserves_native_broken_pipe_outcome() {
    let _serial = crate::support::serial();
    let f = crate::runtime::Fixture::new();
    fs::create_dir_all(f.root.join("home")).unwrap();
    let mut daemon = f.spawn_isolated("");
    let mut direct = Command::new("/usr/bin/yes");
    direct
        .env_clear()
        .env("HOME", f.root.join("home"))
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::runtime::instrumentation::forward(&mut direct);
    let mut native = crate::runtime::child_watchdog::Owned::spawn(&mut direct).unwrap();
    drop(native.child.stdout.take());
    let expected = native.wait("native broken pipe").unwrap();
    assert_eq!(expected.signal(), Some(libc::SIGPIPE));
    for mode in ["off", "on"] {
        let stderr = f.root.join(format!("pipe-{mode}.err"));
        let mut command = cli(&f);
        command
            .args([
                "meter",
                "savings",
                "observe",
                "--mode",
                mode,
                "--scope",
                "pipe-fixture",
                "--",
                "/usr/bin/yes",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(&stderr).unwrap());
        let mut observer = crate::runtime::child_watchdog::Owned::spawn(&mut command).unwrap();
        drop(observer.child.stdout.take());
        let status = observer.wait("observed broken pipe").unwrap();
        assert_eq!(status.signal(), expected.signal(), "{mode}");
        let observation = parse_observation(&fs::read(stderr).unwrap());
        assert!(
            matches!(observation.outcome, arc_ipc::meter::TerminalOutcome::Signaled { signal, .. } if i32::from(signal) == libc::SIGPIPE)
        );
    }
    daemon.stop(libc::SIGTERM);
    f.report();
}
