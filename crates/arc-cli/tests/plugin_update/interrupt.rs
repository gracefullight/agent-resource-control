//! VND-016 item 1 with AT-PLG-03's cancel rule, following the VND-010
//! `install_transaction` pattern: built `arcctl plugins update` of a
//! correctly signed Codex package is interrupted by SIGINT or SIGTERM at a
//! journal state the test observes, against a real daemon. The test owns
//! every synchronization point: the installed package directory's update
//! lock and arcctl's stderr pipe. Nothing sleeps; each wait polls observed
//! state under the 60 s diagnostic watchdog.
use super::support::{Fixture, SKILL};
use crate::{child_watchdog, validator};
use std::{
    fs::{self, File},
    io::{self, PipeReader, PipeWriter, Read, Write},
    os::fd::AsRawFd,
    path::Path,
    process::Stdio,
    thread,
    time::Instant,
};

const SIGNALS: [(libc::c_int, &str); 2] = [
    (libc::SIGINT, "Install cancelled by SIGINT."),
    (libc::SIGTERM, "Install cancelled by SIGTERM."),
];
const RESTORED: &str = "No change made; previous settings restored.\n";

/// The test's hold on the installed package directory's update lock.
struct Held(File);

impl Held {
    fn new(dir: &Path) -> Self {
        let file = File::open(dir).unwrap();
        // SAFETY: the descriptor is open for the call.
        assert_eq!(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) }, 0);
        Self(file)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the descriptor is still open.
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

fn set_nonblocking(fd: &impl AsRawFd, on: bool) {
    let fd = fd.as_raw_fd();
    // SAFETY: the descriptor is open; F_GETFL and F_SETFL take plain ints.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        assert!(flags >= 0, "{}", io::Error::last_os_error());
        let flags = if on {
            flags | libc::O_NONBLOCK
        } else {
            flags & !libc::O_NONBLOCK
        };
        assert_eq!(libc::fcntl(fd, libc::F_SETFL, flags), 0);
    }
}

/// One arcctl run's stderr pipe, owned by this test alone: a non-blocking
/// read end and a second write end with which the test fills the pipe.
struct Stderr {
    reader: PipeReader,
    filler: PipeWriter,
    text: Vec<u8>,
}

impl Stderr {
    /// The pipe and the write end to hand to the child as its stderr.
    fn new() -> (Self, PipeWriter) {
        let (reader, writer) = io::pipe().unwrap();
        set_nonblocking(&reader, true);
        let filler = writer.try_clone().unwrap();
        let pipe = Self {
            reader,
            filler,
            text: Vec::new(),
        };
        (pipe, writer)
    }

    /// Read everything queued now.
    fn drain(&mut self) {
        let mut buffer = [0u8; 8192];
        loop {
            match self.reader.read(&mut buffer) {
                Ok(0) => return,
                Ok(read) => self.text.extend_from_slice(&buffer[..read]),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => panic!("reading arcctl's stderr: {error}"),
            }
        }
    }

    /// Bytes queued in the pipe and not yet read.
    fn queued(&self) -> usize {
        let mut count: libc::c_int = 0;
        // SAFETY: FIONREAD writes one int through the live pointer.
        let result = unsafe { libc::ioctl(self.reader.as_raw_fd(), libc::FIONREAD, &mut count) };
        assert_eq!(result, 0, "{}", io::Error::last_os_error());
        usize::try_from(count).unwrap()
    }

    /// Fill the pipe with NUL bytes until one more byte would block, while
    /// arcctl writes nothing; the byte count queued. The filler shares the
    /// child's open file description, so it is blocking again on return
    /// and arcctl's next stderr write waits for the test to read.
    fn fill(&mut self) -> usize {
        set_nonblocking(&self.filler, true);
        let chunk = [0u8; 4096];
        for size in [chunk.len(), 1] {
            loop {
                match self.filler.write(&chunk[..size]) {
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) => panic!("filling arcctl's stderr: {error}"),
                }
            }
        }
        set_nonblocking(&self.filler, false);
        self.queued()
    }

    /// arcctl's text, without the test's filler.
    fn text(&self) -> String {
        let text: Vec<u8> = self.text.iter().copied().filter(|&b| b != 0).collect();
        String::from_utf8(text).unwrap()
    }
}

/// Poll `done` until it holds, while arcctl runs, within the watchdog.
fn await_state(
    child: &mut child_watchdog::Owned,
    stderr: &mut Stderr,
    what: &str,
    mut done: impl FnMut(&mut Stderr) -> bool,
) {
    let deadline = Instant::now() + child_watchdog::WATCHDOG;
    loop {
        if done(stderr) {
            return;
        }
        if let Some(status) = child.child.try_wait().unwrap() {
            stderr.drain();
            panic!("arcctl exited {status} before {what}: {}", stderr.text());
        }
        assert!(
            Instant::now() < deadline,
            "arcctl did not reach {what} within the watchdog: {}",
            stderr.text()
        );
        thread::yield_now();
    }
}

/// Start the update of `package` while the test holds the package lock,
/// and wait for arcctl's notice that it waits for that lock.
fn start_held(fixture: &Fixture, package: &Path) -> (Held, child_watchdog::Owned, Stderr) {
    let held = Held::new(&fixture.installed);
    let (mut stderr, child_end) = Stderr::new();
    let mut command = fixture.command(&fixture.update_args(package));
    command.stdout(Stdio::null()).stderr(child_end);
    let mut child = child_watchdog::Owned::spawn(&mut command).unwrap();
    drop(command);
    await_state(&mut child, &mut stderr, "the lock notice", |stderr| {
        stderr.drain();
        stderr.text().contains("waiting for it to finish")
    });
    (held, child, stderr)
}

fn send(child: &child_watchdog::Owned, signal: libc::c_int) {
    // SAFETY: the child is owned and has not been reaped.
    assert_eq!(
        unsafe { libc::kill(child.child.id() as libc::pid_t, signal) },
        0
    );
}

/// VND-016 item 1: built arcctl has verified a correctly signed update and
/// published the changed skill inside its journal window, and is held by
/// its next stderr write (`  written: <file>`) on the pipe the test filled.
/// The test observes the update's bytes in the installed skill, then sends
/// SIGINT or SIGTERM; the pipe still holding only the filler proves the
/// signal arrived before that write, inside the window. The journal then
/// restores the previous bytes: arcctl exits 1 with the restore message,
/// and the Codex profile and marketplace are byte-identical, with no
/// temporary left. Without a signal the same update then installs.
#[test]
fn vnd_016_an_interrupted_update_restores_the_previous_bytes() {
    let fixture = Fixture::new();
    let package = fixture.updated("next");
    let skill = fixture.installed.join(SKILL);
    let updated = fs::read(package.join(SKILL)).unwrap();
    assert_ne!(fs::read(&skill).unwrap(), updated);
    for (signal, cause) in SIGNALS {
        let before = fixture.state();
        let (held, mut child, mut stderr) = start_held(&fixture, &package);
        let filled = stderr.fill();
        drop(held);
        await_state(&mut child, &mut stderr, "the published skill", |_| {
            fs::read(&skill).is_ok_and(|bytes| bytes == updated)
        });
        send(&child, signal);
        assert_eq!(
            stderr.queued(),
            filled,
            "{cause}: arcctl wrote past the published skill before the signal"
        );
        stderr.drain();
        let status = child.wait("arcctl plugins update").unwrap();
        stderr.drain();
        let text = stderr.text();
        assert_eq!(status.code(), Some(1), "{status}: {text}");
        assert!(text.contains(&format!("\n  written: {SKILL}\n")), "{text}");
        assert!(text.ends_with(&format!("{cause} {RESTORED}")), "{text}");
        assert!(
            fixture.state() == before,
            "{cause}: the published skill was not restored"
        );
    }
    assert!(fixture.denials().is_empty());
    let output = fixture.update(&package);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        validator::tree(&fixture.installed),
        validator::tree(&package)
    );
}

/// AT-PLG-03 for VND-016, before the first write: SIGINT or SIGTERM reaches
/// built arcctl while it waits at the package lock the test holds, after
/// its notice. The update is cancelled with the journal's message, exits 1
/// and leaves the Codex profile byte-identical.
#[test]
fn vnd_016_a_cancel_while_waiting_for_the_package_lock_writes_nothing() {
    let fixture = Fixture::new();
    let package = fixture.updated("next");
    let before = fixture.state();
    for (signal, cause) in SIGNALS {
        let (held, mut child, mut stderr) = start_held(&fixture, &package);
        send(&child, signal);
        let status = child.wait("arcctl plugins update").unwrap();
        drop(held);
        stderr.drain();
        let text = stderr.text();
        assert_eq!(status.code(), Some(1), "{status}: {text}");
        assert!(!text.contains("  written: "), "{text}");
        assert!(text.ends_with(&format!("{cause} {RESTORED}")), "{text}");
        assert!(
            fixture.state() == before,
            "{cause}: the Codex profile changed"
        );
    }
    assert!(fixture.denials().is_empty());
}
