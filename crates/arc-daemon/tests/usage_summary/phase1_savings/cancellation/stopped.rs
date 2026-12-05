//! Cancellation when a stopped group is only partly resumed.
use super::*;

#[test]
fn cancellation_continues_a_stopped_workload_when_only_observer_resumes() {
    let _serial = crate::support::serial();
    let f = crate::runtime::Fixture::new();
    let script = f.root.join("stopped-cancellation-workload");
    fs::write(&script, SCRIPT).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let mut daemon = f.spawn_isolated("");
    for mode in ["off", "on"] {
        let (mut observer, workload, stderr) =
            gated(&f, &script, mode, &format!("stopped-cancel-{mode}"));
        let root = workload.identity.clone().unwrap();
        let mut workload = Some(workload);
        let observer_pid = observer.child.id() as i32;
        assert_eq!(unsafe { libc::kill(-observer_pid, libc::SIGSTOP) }, 0);
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let mut status = 0;
            let result = unsafe {
                libc::waitpid(observer_pid, &mut status, libc::WNOHANG | libc::WUNTRACED)
            };
            assert!(result >= 0);
            if result == observer_pid {
                assert!(libc::WIFSTOPPED(status));
                break;
            }
            assert!(Instant::now() < deadline, "observer did not stop");
            std::thread::yield_now();
        }
        while !run_stopped(&root) {
            assert!(Instant::now() < deadline, "workload did not stop");
            std::thread::yield_now();
        }
        assert_eq!(unsafe { libc::kill(observer_pid, libc::SIGTERM) }, 0);
        // Deliberately leave the sentinel stopped in the observer's group.
        assert_eq!(unsafe { libc::kill(observer_pid, libc::SIGCONT) }, 0);
        let status = wait_guarded(&mut observer, &mut workload, "stopped cancellation").unwrap();
        assert_eq!(status.signal(), Some(libc::SIGTERM), "{mode}");
        assert_ne!(probe_live(&root), IdentityStatus::VerifiedMatch, "{mode}");
        assert!(fs::read_to_string(stderr)
            .unwrap()
            .contains("SAVINGS_CANCELLED"));
        drop(workload);
    }
    daemon.stop(libc::SIGTERM);
    f.report();
}
