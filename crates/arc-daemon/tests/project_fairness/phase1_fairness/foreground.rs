//! Real controlling terminals. The session leader registers the background
//! wrapper before letting it leave the leader's process group, so cleanup owns
//! both even if the test unwinds between fork and exec.
#[path = "foreground/unknown_barrier.rs"]
mod unknown_barrier;

use super::super::*;
use super::common::*;
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use std::{
    fs::{self, File},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    process::Child,
};

const BACKGROUND: &str = r#"
import os, sys
path, fd, command = sys.argv[1], int(sys.argv[2]), sys.argv[3]
pid = os.fork()
if pid == 0:
    os.read(fd, 1)
    os.close(fd)
    os.setpgid(0, 0)
    os.execv('/bin/sh', ['sh', '-c', 'exec ' + command])
with open(path, 'w') as record:
    record.write(str(pid))
    record.flush()
_, status = os.waitpid(pid, 0)
os._exit(os.WEXITSTATUS(status) if os.WIFEXITED(status) else 128 + os.WTERMSIG(status))
"#;

enum Mode<'a> {
    Foreground,
    ForegroundHook(&'a str, &'a Path),
    Background(&'a str),
    Unknown(&'a str),
}

struct Session {
    child: Child,
    worker: Option<ProcessIdentity>,
    master: Option<File>,
}

impl Session {
    fn start(
        f: &Fixture,
        s: &Sandbox,
        project: &Path,
        name: &str,
        mode: Mode<'_>,
        control: &Path,
    ) -> Self {
        let terminal = !matches!(mode, Mode::Unknown(_));
        let mut master = None;
        let mut slave = None;
        if terminal {
            let (mut m, mut t) = (-1, -1);
            assert_eq!(
                unsafe {
                    libc::openpty(
                        &mut m,
                        &mut t,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                },
                0
            );
            master = Some(unsafe { File::from_raw_fd(m) });
            slave = Some(unsafe { File::from_raw_fd(t) });
        }
        let mut ack = None;
        let pid_file = f.root.join(format!("{name}.pid"));
        let mut command = match mode {
            Mode::Foreground => {
                let mut command = s.arcctl(f, project);
                command.args(["exec", "--", "cargo", "build"]);
                command
            }
            Mode::ForegroundHook(hook, barrier) => {
                let mut command = s.shell(f, project, &format!("exec {hook}"));
                command
                    .env("ARC_PRESSURE_ACCEPTANCE_STAGE", "queued")
                    .env("ARC_PRESSURE_ACCEPTANCE_BARRIER", barrier);
                command
            }
            Mode::Unknown(hook) => s.shell(f, project, &format!("exec {hook}")),
            Mode::Background(hook) => {
                let (write, read) = UnixStream::pair().unwrap();
                let fd = read.as_raw_fd();
                let mut command = s.command(f, "/usr/bin/python3", project);
                command
                    .arg("-c")
                    .arg(BACKGROUND)
                    .arg(&pid_file)
                    .arg(fd.to_string())
                    .arg(hook);
                ack = Some((write, read));
                command
            }
        };
        command
            .env("ARC_FIXTURE_MODE", "success")
            .env("ARC_FIXTURE_MARKER", marker(f, name))
            .env("ARC_FIXTURE_CONTROL", control)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(diagnostics(&marker(f, name), name)).unwrap());
        let master_fd = master.as_ref().map(AsRawFd::as_raw_fd);
        let slave_fd = slave.as_ref().map(AsRawFd::as_raw_fd);
        let ack_fd = ack.as_ref().map(|(_, read)| read.as_raw_fd());
        // SAFETY: only async-signal-safe system calls run after fork.
        unsafe {
            command.pre_exec(move || {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if let Some(fd) = slave_fd {
                    if libc::ioctl(fd, libc::TIOCSCTTY as _, 0) < 0 || libc::dup2(fd, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if fd != 0 {
                        libc::close(fd);
                    }
                }
                if let Some(fd) = master_fd {
                    libc::close(fd);
                }
                if let Some(fd) = ack_fd {
                    if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        drop(slave);
        let mut session = Self {
            child,
            worker: None,
            master,
        };
        if let Some((mut write, read)) = ack {
            drop(read);
            let mut observed = None;
            eventually("background wrapper registered before release", || {
                observed = fs::read_to_string(&pid_file)
                    .ok()
                    .and_then(|text| text.parse::<u32>().ok());
                observed.is_some()
            });
            let pid = observed.unwrap();
            session.worker = Some(ProcessIdentity::capture(pid).unwrap());
            write.write_all(b"x").unwrap();
        }
        session
    }

    fn pid(&self) -> u32 {
        self.worker.as_ref().map_or(self.child.id(), |p| p.pid)
    }
    fn queued(&mut self, db: &rusqlite::Connection, f: &Fixture, name: &str, expected: &str) {
        let pid = self.pid();
        eventually(&format!("{name} queued"), || {
            assert!(
                self.child.try_wait().unwrap().is_none(),
                "{name} exited before queue"
            );
            queue_state(db, pid).as_deref() == Some("QUEUED")
        });
        assert_eq!(starts(&marker(f, name)), 0);
        let signal: String=db.query_row("SELECT a.payload_redacted_json FROM audit_events a JOIN job_lifecycle l ON l.job_id=a.entity_id WHERE l.observer_pid=?1 AND a.event_type='traffic.scheduling.v1'", [pid], |r|r.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<String>(&signal).unwrap(), expected);
        if let Some(master) = &self.master {
            let foreground = unsafe { libc::tcgetpgrp(master.as_raw_fd()) };
            let group = unsafe { libc::getpgid(pid as i32) };
            assert_eq!(foreground, self.child.id() as i32);
            if expected == "foreground" {
                assert_eq!(group, foreground);
            } else {
                assert_ne!(group, foreground);
            }
        }
    }
    fn running(
        &mut self,
        db: &rusqlite::Connection,
        listener: &UnixListener,
        f: &Fixture,
        name: &str,
    ) -> UnixStream {
        let (control, barrier) = native_exec::accept(listener);
        assert_eq!(barrier["ppid"].as_u64(), Some(u64::from(self.pid())));
        let child = barrier["pid"].as_u64().unwrap();
        eventually(&format!("{name} child attached"), || {
            db.query_row("SELECT t.state,l.child_pid FROM traffic_entries t JOIN job_lifecycle l ON l.job_id=t.job_id WHERE l.observer_pid=?1",[self.pid()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<i64>>(1)?)))
                .is_ok_and(|(state,pid)|state=="RUNNING" && pid==Some(child as i64))
        });
        assert_eq!(starts(&marker(f, name)), 1);
        control
    }
    fn finish(&mut self, control: &mut UnixStream, f: &Fixture, name: &str) {
        control.write_all(b"x").unwrap();
        assert!(runtime::child_watchdog::wait_child(&mut self.child, name)
            .unwrap()
            .success());
        assert_eq!(starts(&marker(f, name)), 1);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(worker) = &self.worker {
            if probe_live(worker) == IdentityStatus::VerifiedMatch {
                unsafe {
                    libc::kill(-(worker.pid as i32), libc::SIGKILL);
                    libc::kill(worker.pid as i32, libc::SIGKILL);
                }
            }
        }
        if self.child.try_wait().ok().flatten().is_none() {
            unsafe {
                libc::kill(-(self.child.id() as i32), libc::SIGKILL);
            }
            let _ = self.child.kill();
            let _ =
                runtime::child_watchdog::wait_child(&mut self.child, "terminal session cleanup");
        }
    }
}

pub(super) fn run() {
    preference();
    unknown_fallback();
}

pub(super) fn unknown_barrier_with_other_project_background() {
    unknown_barrier::run();
}

fn preference() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let project = s.project("foreground-project");
    let held = s.project("foreground-holder");
    let mut daemon = f.spawn_isolated("");
    let installed = super::hook::Vendor::Claude.install(&f, &s, &project);
    let db = journey::database(&f);
    let (hold_path, hold_listener) = listener(&f, "fg-holder");
    let mut holder = spawn(&f, &s, &held, "fg-holder", "build", None, Some(&hold_path));
    let mut hold = running(&db, &mut holder, &hold_listener, &f, "fg-holder");
    let (bg_path, bg_listener) = listener(&f, "background");
    let hook = claude_command(&f, &s, &project, &installed, "build", "fg-background");
    let mut background = Session::start(
        &f,
        &s,
        &project,
        "background",
        Mode::Background(&hook),
        &bg_path,
    );
    background.queued(&db, &f, "background", "background");
    let mut foreground = Vec::new();
    for n in 0..3 {
        let name = format!("foreground-{n}");
        let (path, listener) = listener(&f, &name);
        let mut session = Session::start(&f, &s, &project, &name, Mode::Foreground, &path);
        session.queued(&db, &f, &name, "foreground");
        foreground.push((session, listener, name));
    }
    assert_eq!(counts(&db), (4, 1, 1));
    finish(&mut holder, &mut hold, &f, "fg-holder");
    for (session, listener, name) in foreground.iter_mut().take(2) {
        let mut control = session.running(&db, listener, &f, name);
        assert_eq!(
            last_decision(&db, &job_of(&db, session.pid())).1,
            "foreground_preference"
        );
        assert_eq!(
            queue_state(&db, background.pid()).as_deref(),
            Some("QUEUED")
        );
        resources(&db);
        session.finish(&mut control, &f, name);
    }
    let mut bg = background.running(&db, &bg_listener, &f, "background");
    assert_eq!(
        last_decision(&db, &job_of(&db, background.pid())).1,
        "aged_turn"
    );
    assert_eq!(
        queue_state(&db, foreground[2].0.pid()).as_deref(),
        Some("QUEUED")
    );
    background.finish(&mut bg, &f, "background");
    let (session, listener, name) = &mut foreground[2];
    let mut control = session.running(&db, listener, &f, name);
    session.finish(&mut control, &f, name);
    let mut ids = vec![holder.child.id(), background.pid()];
    ids.extend(foreground.iter().map(|(session, _, _)| session.pid()));
    released(&db, &ids);
    assert_eq!(counts(&db).0, 0);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}

fn unknown_fallback() {
    let _serial = support::serial();
    let f = Fixture::new();
    let s = Sandbox::provisioned(&f);
    s.stub("cargo");
    let project = s.project("unknown-project");
    let held = s.project("unknown-holder");
    let mut daemon = f.spawn_isolated("");
    let installed = super::hook::Vendor::Claude.install(&f, &s, &project);
    let db = journey::database(&f);
    let (hold_path, hold_listener) = listener(&f, "unknown-holder");
    let mut holder = spawn(
        &f,
        &s,
        &held,
        "unknown-holder",
        "build",
        None,
        Some(&hold_path),
    );
    let mut hold = running(&db, &mut holder, &hold_listener, &f, "unknown-holder");
    let (unknown_path, unknown_listener) = listener(&f, "unknown");
    let hook = claude_command(&f, &s, &project, &installed, "build", "unknown");
    let mut unknown = Session::start(
        &f,
        &s,
        &project,
        "unknown",
        Mode::Unknown(&hook),
        &unknown_path,
    );
    unknown.queued(&db, &f, "unknown", "unknown");
    let (fg_path, fg_listener) = listener(&f, "unknown-fg");
    let mut fg = Session::start(&f, &s, &project, "unknown-fg", Mode::Foreground, &fg_path);
    fg.queued(&db, &f, "unknown-fg", "foreground");
    finish(&mut holder, &mut hold, &f, "unknown-holder");
    let mut control = unknown.running(&db, &unknown_listener, &f, "unknown");
    assert_eq!(queue_state(&db, fg.pid()).as_deref(), Some("QUEUED"));
    assert_eq!(
        last_decision(&db, &job_of(&db, unknown.pid())).1,
        "admitted"
    );
    unknown.finish(&mut control, &f, "unknown");
    let mut control = fg.running(&db, &fg_listener, &f, "unknown-fg");
    fg.finish(&mut control, &f, "unknown-fg");
    released(&db, &[holder.child.id(), unknown.pid(), fg.pid()]);
    drop(db);
    daemon.stop(libc::SIGTERM);
    f.report();
}
