//! Real controlling terminals for `arcctl` (TRF-010). Every wrapper starts
//! a new session. With a terminal, the session leader acquires a
//! pseudo-terminal as its controlling terminal:
//! - `Foreground`: `arcctl` itself is the session leader, in the terminal's
//!   foreground process group: a verified foreground job.
//! - `Background`: a small session leader (the system `python3`, as in the
//!   daemon's TRF-013 terminal fixture) forks `arcctl` into a process group
//!   of its own that is not the terminal's foreground group: the verified
//!   agent background case. The leader writes the job's pid to `pid_file`
//!   and exits with the job's status.
//! - `None`: no controlling terminal (the unverified, unknown signal).
//!
//! Only `setsid`, `ioctl` and `dup2` run between fork and exec (no second fork in
//! the child of this multi-threaded test process). Both process groups are
//! killed on drop.
use std::{
    fs,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    None,
    Foreground,
    Background,
}

/// The spawned wrapper (or its session leader) and the terminal's master.
pub struct Session {
    pub child: Child,
    pid_file: Option<PathBuf>,
    _master: Option<OwnedFd>,
}

/// Runs argv[2:] in a new process group of this session and waits for it.
const BACKGROUND: &str = r#"
import os, sys
pid = os.fork()
if pid == 0:
    os.setpgid(0, 0)
    os.execv(sys.argv[2], sys.argv[2:])
with open(sys.argv[1], 'w') as record:
    record.write(str(pid))
_, status = os.waitpid(pid, 0)
os._exit(os.WEXITSTATUS(status) if os.WIFEXITED(status) else 128 + os.WTERMSIG(status))
"#;

fn cloexec(fd: i32) {
    assert!(unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } >= 0);
}

impl Session {
    /// Spawn `program` with `args`; `base` returns a command for a program
    /// with the environment, directory and stdio already set.
    pub fn spawn(
        program: &Path,
        args: &[String],
        base: impl Fn(&Path) -> Command,
        terminal: Terminal,
        pid_file: &Path,
    ) -> Self {
        let mut pty = None;
        if terminal != Terminal::None {
            let (mut master, mut slave) = (-1, -1);
            let opened = unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(opened, 0);
            cloexec(master);
            cloexec(slave);
            pty = Some(unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) });
        }
        let mut command = if terminal == Terminal::Background {
            let mut command = base(Path::new("/usr/bin/python3"));
            command
                .arg("-c")
                .arg(BACKGROUND)
                .arg(pid_file)
                .arg(program)
                .args(args);
            command
        } else {
            let mut command = base(program);
            command.args(args);
            command
        };
        let slave_fd = pty.as_ref().map(|(_, slave)| slave.as_raw_fd());
        // SAFETY: only async-signal-safe system calls run after fork.
        unsafe {
            command.pre_exec(move || {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if let Some(slave) = slave_fd {
                    // The terminal is also standard input, as in a shell.
                    if libc::ioctl(slave, libc::TIOCSCTTY as _, 0) < 0 || libc::dup2(slave, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        Self {
            child,
            pid_file: (terminal == Terminal::Background).then(|| pid_file.to_owned()),
            _master: pty.map(|(master, _slave)| master),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let job = self
            .pid_file
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| text.trim().parse::<i32>().ok());
        // The leader waits for its job: while it lives, so may the job.
        if self.child.try_wait().ok().flatten().is_none() {
            unsafe {
                if let Some(pid) = job {
                    libc::kill(-pid, libc::SIGKILL);
                }
                libc::kill(-(self.child.id() as i32), libc::SIGKILL);
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
