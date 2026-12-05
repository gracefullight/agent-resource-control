//! One write-and-verify window shared by the Claude Code, Codex and Cursor
//! installers (VND-010 item 1, AT-PLG-03).
//!
//! [`Journal::begin`] blocks SIGINT and SIGTERM on the calling thread before
//! the installer's first write. Each write is recorded with the bytes the file
//! held before it and is verified by reading the file back. When a write
//! fails, a verification fails, or a signal arrived inside the window,
//! [`Journal::finish`] restores every recorded file to its previous bytes in
//! reverse order, consumes the pending signal and returns an error, so the
//! command exits non-zero. A file whose current bytes are no longer the ones
//! ARC left is never overwritten: another writer's edit is kept and reported.
//! [`Journal::publish`] journals a write before it is published, so a
//! publication followed by a failed cleanup step (an error after the new
//! bytes are already in place) still restores the previous bytes.
use std::{
    ffi::c_int,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    mem::MaybeUninit,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub(crate) const RESTORED: &str = "No change made; previous settings restored.";
const VERIFY_FAILED: &str =
    "The written hook settings did not match what ARC prepared (post-write verification failed).";

/// Blocks SIGINT and SIGTERM for the life of the guard; the previous mask
/// returns on drop.
struct Window {
    previous: libc::sigset_t,
}

fn signal_set(signals: &[c_int]) -> libc::sigset_t {
    let mut set = MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: sigemptyset initialises the set before sigaddset reads it.
    unsafe {
        libc::sigemptyset(set.as_mut_ptr());
        for &signal in signals {
            libc::sigaddset(set.as_mut_ptr(), signal);
        }
        set.assume_init()
    }
}

impl Window {
    fn open() -> Self {
        let blocked = signal_set(&[libc::SIGINT, libc::SIGTERM]);
        let mut previous = signal_set(&[]);
        // SAFETY: both sets are initialised and live for the call.
        unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &blocked, &mut previous) };
        Self { previous }
    }

    /// Consume each blocked SIGINT/SIGTERM pending for this thread or the
    /// process; a signal the caller had already blocked is left pending.
    fn take_pending(&self) -> Option<c_int> {
        let mut pending = signal_set(&[]);
        // SAFETY: the output set is initialised and live for the call.
        if unsafe { libc::sigpending(&mut pending) } != 0 {
            return None;
        }
        let mut taken = None;
        for signal in [libc::SIGINT, libc::SIGTERM] {
            // SAFETY: both sets are initialised.
            let ours = unsafe {
                libc::sigismember(&pending, signal) == 1
                    && libc::sigismember(&self.previous, signal) == 0
            };
            if ours {
                let only = signal_set(&[signal]);
                let mut received = 0;
                // SAFETY: the signal is pending and blocked, so sigwait
                // returns at once with it.
                if unsafe { libc::sigwait(&only, &mut received) } == 0 {
                    taken = Some(received);
                }
            }
        }
        taken
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the saved mask is initialised.
        unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &self.previous, std::ptr::null_mut()) };
    }
}

struct Entry {
    path: PathBuf,
    previous: Option<Vec<u8>>,
    left: Option<Vec<u8>>,
    /// Rewrite the same inode, as for Cursor's flock sidecar owner record.
    in_place: bool,
    /// False while a [`Journal::publish`] write has not reported success:
    /// `left` then holds the bytes ARC was publishing, which may or may not
    /// be in place.
    confirmed: bool,
}

pub(crate) struct Journal {
    temp_prefix: &'static str,
    entries: Vec<Entry>,
    window: Window,
}

fn read_state(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

impl Journal {
    /// Open the masked window. `temp_prefix` names restore temporaries the
    /// same way as the installer's own (`.arc-claude-`, `.arc-codex-`,
    /// `.hooks.json.arc-`), so the install notice already lists them.
    pub(crate) fn begin(temp_prefix: &'static str) -> Self {
        Self {
            temp_prefix,
            entries: Vec::new(),
            window: Window::open(),
        }
    }

    /// Record an ARC write to `path` that replaced `previous` (None: absent)
    /// and verify it by reading the file back: it must now hold `expected`
    /// (None: ARC removed it). The state read is what rollback compares.
    pub(crate) fn record(
        &mut self,
        path: &Path,
        previous: Option<Vec<u8>>,
        expected: Option<&[u8]>,
    ) -> Result<(), &'static str> {
        self.push(path, previous, expected, false)
    }

    /// As [`Journal::record`] for a file ARC rewrites in place.
    pub(crate) fn record_in_place(
        &mut self,
        path: &Path,
        previous: Option<Vec<u8>>,
        expected: Option<&[u8]>,
    ) -> Result<(), &'static str> {
        self.push(path, previous, expected, true)
    }

    fn push(
        &mut self,
        path: &Path,
        previous: Option<Vec<u8>>,
        expected: Option<&[u8]>,
        in_place: bool,
    ) -> Result<(), &'static str> {
        let left = read_state(path).map_err(|_| VERIFY_FAILED)?;
        let verified = left.as_deref() == expected;
        self.entries.push(Entry {
            path: path.to_path_buf(),
            previous,
            left,
            in_place,
            confirmed: true,
        });
        if verified {
            Ok(())
        } else {
            Err(VERIFY_FAILED)
        }
    }

    /// Journal a write of `expected` over `previous` (None: absent) at
    /// `path` before running `write`, which publishes it. When `write`
    /// succeeds the file is verified as by [`Journal::record`]. When it
    /// fails, the entry stays journaled: if ARC's bytes were published
    /// before the failure (for example the temporary file could not be
    /// removed afterwards), rollback restores `previous`; if they were not,
    /// there is nothing of ARC's to undo.
    pub(crate) fn publish(
        &mut self,
        path: &Path,
        previous: Option<Vec<u8>>,
        expected: &[u8],
        write: impl FnOnce() -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        self.entries.push(Entry {
            path: path.to_path_buf(),
            previous,
            left: Some(expected.to_vec()),
            in_place: false,
            confirmed: false,
        });
        write()?;
        let left = read_state(path).map_err(|_| VERIFY_FAILED)?;
        let verified = left.as_deref() == Some(expected);
        let entry = self.entries.last_mut().expect("journaled above");
        entry.left = left;
        entry.confirmed = true;
        if verified {
            Ok(())
        } else {
            Err(VERIFY_FAILED)
        }
    }

    /// Close the window. A failure or a signal received inside it rolls
    /// every recorded write back; the returned error names the cause and
    /// the restore outcome.
    pub(crate) fn finish(self, result: Result<(), &'static str>) -> Result<(), &'static str> {
        let signal = self.window.take_pending();
        let cause = match (result, signal) {
            (Ok(()), None) => return Ok(()),
            (Err(cause), _) => cause,
            (Ok(()), Some(libc::SIGINT)) => "Install cancelled by SIGINT.",
            (Ok(()), Some(_)) => "Install cancelled by SIGTERM.",
        };
        let mut kept = Vec::new();
        for entry in self.entries.iter().rev() {
            if !self.restore(entry) {
                kept.push(entry.path.display().to_string());
            }
        }
        drop(self.window);
        let message = if kept.is_empty() {
            format!("{cause} {RESTORED}")
        } else {
            format!(
                "{cause} ARC restored the files it changed except {}, which changed again and was kept; review it before retrying.",
                kept.join(", ")
            )
        };
        // The command exits right after printing this message.
        Err(Box::leak(message.into_boxed_str()))
    }

    fn restore(&self, entry: &Entry) -> bool {
        match read_state(&entry.path) {
            Ok(current) if current == entry.left => {}
            // An unconfirmed publication whose bytes are not in place left
            // nothing of ARC's at the path.
            _ if !entry.confirmed => return true,
            _ => return false,
        }
        let Some(previous) = entry.previous.as_deref() else {
            return match fs::remove_file(&entry.path) {
                Ok(()) => true,
                Err(error) => error.kind() == io::ErrorKind::NotFound,
            };
        };
        if entry.in_place {
            return OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&entry.path)
                .and_then(|mut file| {
                    file.set_len(0)?;
                    file.write_all(previous)?;
                    file.sync_data()
                })
                .is_ok();
        }
        self.replace(&entry.path, previous).is_ok()
    }

    /// Publish `bytes` at `path` by rename, keeping the current file's
    /// access metadata; the temporary never outlives the call.
    fn replace(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let id = arc_core::process_identity::random_job_id()
            .map_err(|_| io::Error::from(io::ErrorKind::Other))?;
        let temporary = parent.join(format!("{}{id}.tmp", self.temp_prefix));
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temporary)?;
            file.write_all(bytes)?;
            file.flush()?;
            if let Ok(current) = File::open(path) {
                preserve(&current, &file)?;
            } else {
                file.set_permissions(fs::Permissions::from_mode(0o600))?;
            }
            fs::rename(&temporary, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }
}

#[cfg(target_os = "macos")]
fn preserve(source: &File, destination: &File) -> io::Result<()> {
    use std::os::unix::io::AsRawFd;
    unsafe extern "C" {
        fn fcopyfile(from: i32, to: i32, state: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    // COPYFILE_METADATA = COPYFILE_ACL | COPYFILE_STAT | COPYFILE_XATTR.
    // SAFETY: both descriptors are open, and a null state is allowed.
    if unsafe {
        fcopyfile(
            source.as_raw_fd(),
            destination.as_raw_fd(),
            std::ptr::null_mut(),
            7,
        )
    } == 0
    {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "macos"))]
fn preserve(source: &File, destination: &File) -> io::Result<()> {
    destination.set_permissions(source.metadata()?.permissions())
}

#[cfg(test)]
#[path = "transaction_tests.rs"]
mod tests;
