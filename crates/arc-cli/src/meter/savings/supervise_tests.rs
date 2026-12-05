use super::*;
use launch::pipe;
use std::{
    fs,
    os::{fd::OwnedFd, unix::process::CommandExt},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

struct FixtureChild(std::process::Child, bool);
impl Drop for FixtureChild {
    fn drop(&mut self) {
        if self.1 {
            // This exact child leads a private group and remains unreaped.
            unsafe { libc::kill(-(self.0.id() as i32), libc::SIGKILL) };
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

struct Cleanup(std::path::PathBuf, Option<ProcessIdentity>);
impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Some(survivor) = &self.1 {
            if arc_core::process_identity::probe_live(survivor)
                == arc_core::process_identity::IdentityStatus::VerifiedMatch
            {
                unsafe { libc::kill(survivor.pid as i32, libc::SIGKILL) };
            }
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(prefix: &str) -> Cleanup {
    let root = std::env::temp_dir().join(format!(
        "{prefix}-{}",
        arc_core::process_identity::random_job_id().unwrap()
    ));
    fs::create_dir(&root).unwrap();
    Cleanup(root, None)
}

/// Re-run one named test alone in a private group with a cleared environment.
fn isolated(test: &str, envs: &[(&str, &std::ffi::OsStr)], home: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env_clear()
        .process_group(0)
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .args(["--exact", test, "--nocapture"])
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    for (key, value) in envs {
        command.env(key, value);
    }
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    command
}

fn wait_exit(child: &mut FixtureChild, label: &str) -> std::process::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            child.1 = false;
            return status;
        }
        assert!(Instant::now() < deadline, "{label} timed out");
        std::thread::yield_now();
    }
}

fn read_exact(fd: &OwnedFd, bytes: &mut [u8]) {
    for byte in bytes.iter_mut() {
        *byte = launch::read_byte(fd.as_raw_fd())
            .unwrap()
            .expect("fixture pipe closed");
    }
}

fn stopped(pid: u32) -> bool {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as i32;
    let written = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    written == size && info.pbi_status == libc::SSTOP
}

fn wait_stopped(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !stopped(pid) {
        assert!(Instant::now() < deadline, "workload root did not stop");
        std::thread::yield_now();
    }
}

/// Deliver SIGINT on the calling thread, so the observer's handler runs
/// before this returns.
fn cancel() {
    assert_eq!(unsafe { libc::raise(libc::SIGINT) }, 0);
}

/// Whether the supervisor authorized launch before the cancellation.
fn stage_launched(stage: &str) -> bool {
    matches!(stage, "after-go" | "stopped-after-go")
}

const STAGE: &str = "ARC_TEST_SAVINGS_LAUNCH_STAGE";
const MARKER: &str = "ARC_TEST_SAVINGS_LAUNCH_MARKER";

fn launch_stage(stage: &str, marker: std::ffi::OsString) {
    let supervisor = Supervisor::install().unwrap();
    let args = vec![
        "sh".into(),
        "-c".into(),
        "printf started > \"$1\"".into(),
        "sh".into(),
        marker.clone(),
    ];
    let (pid_read, pid_write) = pipe().unwrap();
    let (hold_read, hold_write) = pipe().unwrap();
    let (forwarded_read, forwarded_write) = pipe().unwrap();
    let mut hooks = Hooks::default();
    let before_exec = stage == "after-go";
    if before_exec {
        hooks.before_exec = Some((pid_write, hold_read));
        hooks.forwarded = Some(forwarded_write);
    } else {
        hooks.before_go = Some((pid_write, hold_read));
        hooks.stop_root = match stage {
            "stopped-before-go" => Some(false),
            "stopped-after-go" => Some(true),
            _ => None,
        };
    }
    let stage_name = stage.to_owned();
    let stage = stage.to_owned();
    let controller = std::thread::spawn(move || {
        let release = || launch::write_all(hold_write.as_raw_fd(), &[1]).unwrap();
        match stage.as_str() {
            // Cancellation is pending at the supervisor's launch decision.
            "before-go" => {
                read_exact(&pid_read, &mut [0; 4]);
                cancel();
                release();
            }
            // The gated root is stopped; its cancellation must still end it.
            "stopped-before-go" => {
                let mut pid = [0; 4];
                read_exact(&pid_read, &mut pid);
                wait_stopped(u32::from_le_bytes(pid));
                cancel();
                release();
            }
            // Launch was authorized and the root holds before exec while
            // the cancellation is received and forwarded to it.
            "after-go" => {
                read_exact(&pid_read, &mut [0]);
                cancel();
                let mut signal = [0];
                read_exact(&forwarded_read, &mut signal);
                assert_eq!(i32::from(signal[0]), libc::SIGINT);
                release();
            }
            // The launched root stopped itself before exec.
            "stopped-after-go" => {
                let mut pid = [0; 4];
                read_exact(&pid_read, &mut pid);
                release();
                wait_stopped(u32::from_le_bytes(pid));
                cancel();
            }
            _ => unreachable!("unknown launch stage"),
        }
    });
    let result = supervisor
        .run_with(Path::new("/bin/sh"), &args, hooks)
        .unwrap();
    controller.join().unwrap();
    let launched = stage_launched(&stage_name);
    match result {
        Run::NotStarted { signal } if !launched => assert_eq!(signal, libc::SIGINT),
        Run::Reaped {
            status, cancelled, ..
        } if launched => {
            // The forwarded signal ended the root before its exec.
            assert_eq!(cancelled, Some(libc::SIGINT));
            assert_eq!(status.signal(), Some(libc::SIGINT), "{status}");
        }
        Run::CleanupIncomplete { error, .. } => panic!("cleanup failed: {error}"),
        _ => panic!("{stage_name}: unexpected launch decision"),
    }
    assert_eq!(supervisor.cancellation(), Some(libc::SIGINT));
    assert!(!Path::new(&marker).exists(), "the workload executed");
}

#[test]
fn launch_boundary_cancels_before_exec() {
    if let (Ok(stage), Some(marker)) = (std::env::var(STAGE), std::env::var_os(MARKER)) {
        return launch_stage(&stage, marker);
    }
    let cleanup = scratch("arc-gate");
    for stage in [
        "before-go",
        "stopped-before-go",
        "after-go",
        "stopped-after-go",
    ] {
        let marker = cleanup.0.join(stage);
        let mut command = isolated(
            "meter::savings::supervise::tests::launch_boundary_cancels_before_exec",
            &[(STAGE, stage.as_ref()), (MARKER, marker.as_os_str())],
            &cleanup.0,
        );
        command.stderr(Stdio::inherit());
        let mut child = FixtureChild(command.spawn().unwrap(), true);
        let status = wait_exit(&mut child, stage);
        assert!(
            status.success(),
            "launch boundary failed at {stage}: {status}"
        );
        assert!(!marker.exists(), "{stage}: the workload executed");
    }
}

#[test]
fn pending_cancellation_with_failed_cleanup_reports_survivor_before_exit() {
    const PIDFILE: &str = "ARC_TEST_SAVINGS_CLEANUP_PIDFILE";
    if let Some(pidfile) = std::env::var_os(PIDFILE) {
        let supervisor = Supervisor::install().unwrap();
        let hooks = Hooks {
            kill: Some(|_| Err(io::Error::from_raw_os_error(libc::EPERM))),
            ..Hooks::default()
        };
        // The asynchronous sleep ignores SIGINT; the exec'd root does not.
        let args = vec![
            "sh".into(),
            "-c".into(),
            "/bin/sleep 300 & printf '%s\\n' \"$!\" > \"$1\"; exec /bin/sleep 300".into(),
            "sh".into(),
            pidfile,
        ];
        let run = supervisor
            .run_with(Path::new("/bin/sh"), &args, hooks)
            .unwrap();
        let Run::CleanupIncomplete { error, signal } = run else {
            panic!("cleanup failure was not reported");
        };
        supervisor.abandon(&incomplete_report(&error), signal);
    }
    let mut cleanup = scratch("arc-cleanup");
    let pidfile = cleanup.0.join("survivor");
    let stderr = cleanup.0.join("observer.err");
    let mut command = isolated(
        "meter::savings::supervise::tests::pending_cancellation_with_failed_cleanup_reports_survivor_before_exit",
        &[(PIDFILE, pidfile.as_os_str())],
        &cleanup.0,
    );
    command.stderr(fs::File::create(&stderr).unwrap());
    let mut child = FixtureChild(command.spawn().unwrap(), true);
    let deadline = Instant::now() + Duration::from_secs(60);
    let survivor = loop {
        if let Some(pid) = fs::read_to_string(&pidfile)
            .ok()
            .and_then(|t| t.lines().next().and_then(|l| l.parse().ok()))
        {
            break ProcessIdentity::capture(pid).unwrap();
        }
        assert!(Instant::now() < deadline, "descendant did not start");
        std::thread::yield_now();
    };
    cleanup.1 = Some(survivor.clone());
    assert_eq!(unsafe { libc::kill(child.0.id() as i32, libc::SIGINT) }, 0);
    let status = wait_exit(&mut child, "observer");
    let text = fs::read_to_string(&stderr).unwrap();
    assert_eq!(status.signal(), Some(libc::SIGINT), "{text}");
    assert!(text.contains("SAVINGS_CLEANUP_INCOMPLETE"), "{text}");
    assert!(text.contains(&format!("PID {}", survivor.pid)), "{text}");
    assert_eq!(
        arc_core::process_identity::probe_live(&survivor),
        arc_core::process_identity::IdentityStatus::VerifiedMatch,
        "the injected kill failure should leave the survivor live"
    );
}

#[test]
fn supervisor_reports_round_trip_and_reject_malformed_bytes() {
    let root = ProcessIdentity {
        pid: 42,
        start_token: "token".into(),
        boot_id: "boot".into(),
    };
    let timing = Timing {
        started_at_ms: 1,
        finished_at_ms: 2,
        elapsed_ns: 3,
    };
    let outcomes = [
        report::Outcome::Run(Run::NotStarted { signal: 2 }),
        report::Outcome::Run(Run::Reaped {
            status: exit_status(17 << 8),
            cancelled: Some(15),
            timing,
            root: root.clone(),
        }),
        report::Outcome::Run(Run::CleanupIncomplete {
            error: io::Error::other("PID 7: denied"),
            signal: 1,
        }),
    ];
    for outcome in &outcomes {
        let bytes = report::encode(outcome);
        let decoded = report::decode(&bytes).unwrap().unwrap();
        match (outcome, decoded) {
            (
                report::Outcome::Run(Run::NotStarted { signal: a }),
                Run::NotStarted { signal: b },
            ) => {
                assert_eq!(*a, b)
            }
            (
                report::Outcome::Run(Run::Reaped { .. }),
                Run::Reaped {
                    status,
                    cancelled,
                    timing,
                    root: decoded,
                },
            ) => {
                assert_eq!(status.code(), Some(17));
                assert_eq!(cancelled, Some(15));
                assert_eq!(
                    (
                        timing.started_at_ms,
                        timing.finished_at_ms,
                        timing.elapsed_ns
                    ),
                    (1, 2, 3)
                );
                assert_eq!(decoded, root);
            }
            (
                report::Outcome::Run(Run::CleanupIncomplete { .. }),
                Run::CleanupIncomplete { error, signal },
            ) => {
                assert_eq!(signal, 1);
                assert!(error.to_string().contains("PID 7"));
            }
            _ => panic!("report changed kind"),
        }
        // A truncated or extended report is never accepted.
        assert!(report::decode(&bytes[..bytes.len() - 1]).unwrap().is_none());
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(report::decode(&longer).unwrap().is_none());
    }
    let failed = report::encode(&report::Outcome::Failed(io::Error::from_raw_os_error(
        libc::ENOENT,
    )));
    assert_eq!(
        report::decode(&failed).unwrap_err().raw_os_error(),
        Some(libc::ENOENT)
    );
    assert!(report::decode(&[]).unwrap().is_none());
    assert!(report::decode(&[9]).unwrap().is_none());
}
