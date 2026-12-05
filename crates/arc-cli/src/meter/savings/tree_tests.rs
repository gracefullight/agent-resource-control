use super::*;
use std::{
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
};

struct Fixture(Child);
impl Drop for Fixture {
    fn drop(&mut self) {
        // This is a private group whose direct child has not been reaped.
        unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
        let _ = self.0.wait();
    }
}

#[test]
fn cleanup_reports_kill_failure_and_deadline_with_live_owned_identity() {
    let mut command = Command::new("/bin/sh");
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", std::env::temp_dir())
        .args(["-c", "/bin/sleep 300 & wait"])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    let child = Fixture(command.spawn().unwrap());
    let root = ProcessIdentity::capture(child.0.id()).unwrap();
    let mut tree = Tree::new(root, None, None).unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        tree.refresh(true);
        if !tree.members.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "descendant did not start");
        std::thread::yield_now();
    }
    let descendant = tree.members[0].identity.clone();
    let error = tree
        .terminate_with(deadline, |_| Err(io::Error::from_raw_os_error(libc::EPERM)))
        .unwrap_err();
    assert!(
        error.to_string().contains(&descendant.pid.to_string()),
        "{error}"
    );
    assert_eq!(probe_live(&descendant), IdentityStatus::VerifiedMatch);
    assert!(tree.members.iter().any(|m| m.identity == descendant));

    let error = tree.terminate_with(Instant::now(), |_| Ok(())).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(
        error.to_string().contains(&descendant.pid.to_string()),
        "{error}"
    );
    assert_eq!(probe_live(&descendant), IdentityStatus::VerifiedMatch);
    tree.terminate().unwrap();
}

#[test]
fn unrelated_younger_process_joining_group_is_not_owned_or_signalled() {
    struct Killed(Child);
    impl Drop for Killed {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let spawn = |group: i32| {
        let mut command = Command::new("/bin/sleep");
        command
            .env_clear()
            .env("HOME", std::env::temp_dir())
            .arg("300")
            .process_group(group)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", profile);
        }
        Killed(command.spawn().unwrap())
    };
    // The test, not the workload, creates the younger sibling. Its group
    // membership is therefore not proof of descent from the workload.
    let root = spawn(0);
    let sibling = spawn(root.0.id() as i32);
    let identity = ProcessIdentity::capture(root.0.id()).unwrap();
    let sibling_identity = ProcessIdentity::capture(sibling.0.id()).unwrap();
    let mut tree = Tree::new(identity.clone(), None, None).unwrap();
    tree.forward(libc::SIGKILL);
    let deadline = Instant::now() + Duration::from_secs(60);
    while probe_live(&identity) == IdentityStatus::VerifiedMatch {
        assert!(Instant::now() < deadline, "workload did not terminate");
        std::thread::yield_now();
    }
    assert_eq!(
        probe_live(&sibling_identity),
        IdentityStatus::VerifiedMatch,
        "unrelated group member was signalled"
    );
}
