//! Controlled races at the supervision handoff boundaries.
#[path = "supervise_blocked_signal_tests.rs"]
mod blocked_signal_tests;
#[path = "supervise_foreground_signal_tests.rs"]
mod foreground_signal_tests;
#[path = "supervise_interleavings_guard_tests.rs"]
mod guard_tests;
use super::*;
use arc_core::process_identity::{probe_live, IdentityStatus};
use std::{
    fs,
    os::{
        fd::{FromRawFd, OwnedFd, RawFd},
        unix::process::CommandExt,
    },
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const CASE: &str = "ARC_SAVINGS_INTERLEAVING";
const HOME_DIR: &str = "ARC_SAVINGS_INTERLEAVING_HOME";

struct ChildGuard(Child, bool);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if self.1 {
            // The fixture child leads its own group and remains unreaped.
            unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// Captured fixture children can outlive the observer and its process group.
/// Never signal a PID after its captured identity stops matching.
struct IdentityGuard(ProcessIdentity);
impl Drop for IdentityGuard {
    fn drop(&mut self) {
        if probe_live(&self.0) == IdentityStatus::VerifiedMatch {
            unsafe { libc::kill(self.0.pid as i32, libc::SIGKILL) };
        }
    }
}

struct Scratch(std::path::PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "arc-savings-interleaving-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn inherited(fd: &OwnedFd) {
    assert_eq!(unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, 0) }, 0);
}

fn child_fd(name: &str) -> OwnedFd {
    let fd: RawFd = std::env::var(name).unwrap().parse().unwrap();
    unsafe { OwnedFd::from_raw_fd(fd) }
}

fn command(case: &str, test: &str, home: &Path, fds: &[(&str, &OwnedFd)]) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env(CASE, case)
        .env(HOME_DIR, home)
        .process_group(0)
        .args(["--exact", test, "--nocapture"])
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    for (name, fd) in fds {
        inherited(fd);
        command.env(name, fd.as_raw_fd().to_string());
    }
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    command
}

fn read_exact(fd: &OwnedFd, bytes: &mut [u8]) {
    let deadline = Instant::now() + Duration::from_secs(60);
    for byte in bytes {
        loop {
            assert!(Instant::now() < deadline, "fixture pipe timed out");
            let mut poll = libc::pollfd {
                fd: fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut poll, 1, 100) } > 0 {
                *byte = launch::read_byte(fd.as_raw_fd())
                    .unwrap()
                    .expect("fixture pipe closed");
                break;
            }
        }
    }
}

fn read_pid(fd: &OwnedFd) -> u32 {
    let mut bytes = [0; 4];
    read_exact(fd, &mut bytes);
    u32::from_le_bytes(bytes)
}

fn release(fd: &OwnedFd) {
    launch::write_all(fd.as_raw_fd(), &[1]).unwrap();
}

fn wait_child(child: &mut ChildGuard) -> std::process::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            child.1 = false;
            return status;
        }
        assert!(Instant::now() < deadline, "fixture child timed out");
        std::thread::yield_now();
    }
}

fn wait_stopped(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of_val(&info) as i32;
        let n = unsafe {
            libc::proc_pidinfo(
                pid as i32,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            )
        };
        if n == size && info.pbi_status == libc::SSTOP {
            return;
        }
        assert!(Instant::now() < deadline, "PID {pid} did not stop");
        std::thread::yield_now();
    }
}

fn wait_gone(identity: &ProcessIdentity) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let status = probe_live(identity);
        if matches!(status, IdentityStatus::Missing | IdentityStatus::Mismatch) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "PID {} termination unconfirmed: {status:?}",
            identity.pid
        );
        std::thread::yield_now();
    }
}

fn shell_args(marker: &Path) -> Vec<OsString> {
    vec![
        "sh".into(),
        "-c".into(),
        "printf 'started\\n' >> \"$1\"".into(),
        "sh".into(),
        marker.as_os_str().to_owned(),
    ]
}

#[test]
fn group_stop_after_sentinel_before_launch_waits_for_resume() {
    let test = "meter::savings::supervise::interleavings_tests::group_stop_after_sentinel_before_launch_waits_for_resume";
    if std::env::var(CASE).ok().as_deref() == Some("group") {
        let home = std::env::var_os(HOME_DIR).unwrap();
        let marker = Path::new(&home).join("started");
        let hooks = Hooks {
            before_go: Some((child_fd("GO_NOTIFY"), child_fd("GO_HOLD"))),
            before_forward: Some((child_fd("FWD_NOTIFY"), child_fd("FWD_HOLD"))),
            ..Hooks::default()
        };
        let observer = Supervisor::install().unwrap();
        let result = observer
            .run_with(Path::new("/bin/sh"), &shell_args(&marker), hooks)
            .unwrap();
        assert!(matches!(result, Run::Reaped { status, cancelled: None, .. } if status.success()));
        return;
    }
    let home = Scratch::new();
    let (go_notify_read, go_notify_write) = launch::pipe().unwrap();
    let (go_hold_read, go_hold_write) = launch::pipe().unwrap();
    let (fwd_notify_read, fwd_notify_write) = launch::pipe().unwrap();
    let (fwd_hold_read, fwd_hold_write) = launch::pipe().unwrap();
    let mut child = ChildGuard(
        command(
            "group",
            test,
            &home.0,
            &[
                ("GO_NOTIFY", &go_notify_write),
                ("GO_HOLD", &go_hold_read),
                ("FWD_NOTIFY", &fwd_notify_write),
                ("FWD_HOLD", &fwd_hold_read),
            ],
        )
        .spawn()
        .unwrap(),
        true,
    );
    drop((
        go_notify_write,
        go_hold_read,
        fwd_notify_write,
        fwd_hold_read,
    ));
    let root = read_pid(&go_notify_read);
    let observer = child.0.id();
    assert_eq!(unsafe { libc::getpgid(root as i32) }, observer as i32);
    assert_eq!(unsafe { libc::kill(-(observer as i32), libc::SIGSTOP) }, 0);
    wait_stopped(observer);
    wait_stopped(root);
    release(&go_hold_write);
    read_exact(&fwd_notify_read, &mut [0]);
    assert!(
        !home.0.join("started").exists(),
        "workload ran while observer was stopped"
    );
    assert_eq!(unsafe { libc::kill(-(observer as i32), libc::SIGCONT) }, 0);
    release(&fwd_hold_write);
    assert!(wait_child(&mut child).success());
    assert_eq!(
        fs::read_to_string(home.0.join("started")).unwrap(),
        "started\n"
    );
}

#[test]
fn observer_death_during_signal_handoff_does_not_strand_children() {
    let test = "meter::savings::supervise::interleavings_tests::observer_death_during_signal_handoff_does_not_strand_children";
    if std::env::var(CASE).ok().as_deref() == Some("death") {
        let notify = child_fd("SIGNAL_NOTIFY");
        let hold = child_fd("SIGNAL_HOLD");
        signals::set_test_pause(notify.as_raw_fd(), hold.as_raw_fd());
        let hooks = Hooks {
            before_sentinel: Some((child_fd("SUP_NOTIFY"), child_fd("SUP_HOLD"))),
            before_go: Some((child_fd("GO_NOTIFY"), child_fd("GO_HOLD"))),
            ..Hooks::default()
        };
        let home = std::env::var_os(HOME_DIR).unwrap();
        let observer = Supervisor::install().unwrap();
        let _ = observer.run_with(
            Path::new("/bin/sh"),
            &shell_args(&Path::new(&home).join("started")),
            hooks,
        );
        panic!("the controlling test must kill this observer");
    }
    let home = Scratch::new();
    let (sup_notify_read, sup_notify_write) = launch::pipe().unwrap();
    let (sup_hold_read, sup_hold_write) = launch::pipe().unwrap();
    let (go_notify_read, go_notify_write) = launch::pipe().unwrap();
    let (go_hold_read, go_hold_write) = launch::pipe().unwrap();
    let (signal_notify_read, signal_notify_write) = launch::pipe().unwrap();
    let (signal_hold_read, _signal_hold_write) = launch::pipe().unwrap();
    let mut child = ChildGuard(
        command(
            "death",
            test,
            &home.0,
            &[
                ("SUP_NOTIFY", &sup_notify_write),
                ("SUP_HOLD", &sup_hold_read),
                ("GO_NOTIFY", &go_notify_write),
                ("GO_HOLD", &go_hold_read),
                ("SIGNAL_NOTIFY", &signal_notify_write),
                ("SIGNAL_HOLD", &signal_hold_read),
            ],
        )
        .spawn()
        .unwrap(),
        true,
    );
    drop((
        sup_notify_write,
        sup_hold_read,
        go_notify_write,
        go_hold_read,
        signal_notify_write,
        signal_hold_read,
    ));
    let supervisor = IdentityGuard(ProcessIdentity::capture(read_pid(&sup_notify_read)).unwrap());
    release(&sup_hold_write);
    let root = IdentityGuard(ProcessIdentity::capture(read_pid(&go_notify_read)).unwrap());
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
    assert_eq!(unsafe { libc::kill(child.0.id() as i32, libc::SIGTERM) }, 0);
    read_exact(&signal_notify_read, &mut [0]);
    assert_eq!(unsafe { libc::kill(child.0.id() as i32, libc::SIGKILL) }, 0);
    assert_eq!(wait_child(&mut child).signal(), Some(libc::SIGKILL));
    release(&go_hold_write);
    wait_gone(&root.0);
    wait_gone(&sentinel.0);
    wait_gone(&supervisor.0);
    assert!(!home.0.join("started").exists());
}

#[test]
fn signal_after_final_acknowledgement_preserves_success_and_descendant() {
    let test = "meter::savings::supervise::interleavings_tests::signal_after_final_acknowledgement_preserves_success_and_descendant";
    if std::env::var(CASE).ok().as_deref() == Some("late") {
        let home = std::env::var_os(HOME_DIR).unwrap();
        let pidfile = Path::new(&home).join("survivor");
        let (notify_read, notify_write) = launch::pipe().unwrap();
        let (hold_read, hold_write) = launch::pipe().unwrap();
        let hooks = Hooks {
            after_final_drain: Some((notify_write, hold_read)),
            ..Hooks::default()
        };
        let controller = std::thread::spawn(move || {
            read_exact(&notify_read, &mut [0]);
            let pid = fs::read_to_string(pidfile).unwrap().parse().unwrap();
            // Install ownership immediately: an assertion or pipe failure
            // below must not strand the captured survivor.
            let survivor = IdentityGuard(ProcessIdentity::capture(pid).unwrap());
            assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
            release(&hold_write);
            survivor
        });
        let args = vec![
            "sh".into(),
            "-c".into(),
            "/bin/sleep 300 & printf '%s' \"$!\" > \"$1\"".into(),
            "sh".into(),
            Path::new(&home).join("survivor").into_os_string(),
        ];
        let observer = Supervisor::install().unwrap();
        let result = observer
            .run_with(Path::new("/bin/sh"), &args, hooks)
            .unwrap();
        let survivor = controller.join().unwrap();
        assert!(matches!(result, Run::Reaped { status, cancelled: None, .. } if status.success()));
        assert_eq!(observer.cancellation(), None);
        assert_eq!(probe_live(&survivor.0), IdentityStatus::VerifiedMatch);
        return;
    }
    let home = Scratch::new();
    let mut child = ChildGuard(command("late", test, &home.0, &[]).spawn().unwrap(), true);
    assert!(wait_child(&mut child).success());
}

#[test]
fn blocked_inherited_signal_after_last_check_cannot_start_workload() {
    let test = "meter::savings::supervise::interleavings_tests::blocked_inherited_signal_after_last_check_cannot_start_workload";
    blocked_signal_tests::run(test);
}
