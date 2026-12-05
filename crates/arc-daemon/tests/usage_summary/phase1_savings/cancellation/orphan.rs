//! Guard regression for the owned foreign fixture child.
use super::*;

/// A forked, not-yet-execed foreign child can be moved into the observer's
/// process group after the workload starts, even though it is older.
struct Foreign(libc::pid_t);
impl Foreign {
    fn older() -> Self {
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0);
        if pid == 0 {
            unsafe {
                libc::setpgid(0, 0);
                loop {
                    libc::pause();
                }
            }
        }
        // Own the child before any wait can fail, so it is killed and reaped
        // on every exit path.
        let guard = Self(pid);
        let deadline = Instant::now() + Duration::from_secs(60);
        while unsafe { libc::getpgid(pid) } != pid {
            assert!(
                Instant::now() < deadline,
                "foreign child did not establish group"
            );
            std::thread::yield_now();
        }
        guard
    }
}
impl Drop for Foreign {
    fn drop(&mut self) {
        unsafe {
            libc::kill(self.0, libc::SIGKILL);
            libc::waitpid(self.0, std::ptr::null_mut(), 0);
        }
    }
}

#[test]
fn foreign_child_guard_kills_and_reaps_on_unwind() {
    let mut pid = 0;
    let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let foreign = Foreign::older();
        pid = foreign.0;
        panic!("exercise the foreign child guard on unwind");
    }));
    assert!(unwind.is_err());
    assert!(pid > 0);
    // Reaped: no zombie remains to be waited for.
    assert_eq!(
        unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) },
        -1
    );
    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::ECHILD)
    );
}
