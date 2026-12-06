//! Poll cadence of one queued wrapper.
//!
//! A `FIFO` reply says this job is not the queue head: no poll of its own can
//! admit it before another job is admitted. Two rules keep a deep queue from
//! saturating the daemon's bounded SQLite queue, which at 101 waiters used to
//! return `DB_BUSY` until confirmed waiters failed open.
//!
//! - A waiter behind the head doubles its delay from 40 ms up to a ceiling.
//!   The head, and a waiter held for any other reason, keeps the 40 ms
//!   cadence, so the job that can start next still starts promptly.
//! - Waiters behind the head poll one at a time. Each takes an advisory lock
//!   on one file beside the socket for the duration of its poll, so however
//!   many wait, they add one request while the daemon answers.
//!
//! The lock is an optimisation only: when the file cannot be used the waiter
//! polls on its cadence without it. A waiter polls without the lock once the
//! turn has stayed with one holder for 64 slices (2.56 s, its longest delay):
//! each waiter that takes the turn stamps the file's modification time, and
//! a waiter restarts its count whenever that stamp changes. A wrapper that is
//! stopped while it holds the lock therefore cannot stop the others: a waiter
//! polls at the latest 5.12 s after its previous reply once turns stop
//! changing hands. While they do change hands the waiter keeps waiting, so a
//! deep queue on a slow or busy host still adds one request at a time; an
//! elapsed-time bound alone let starved waiters poll together and saturate
//! the daemon's queue when each turn took longer than usual.
//! Every delay and every lock attempt is taken in 40 ms slices, so a signal
//! cancels within one slice as before.
use arc_ipc::traffic::WaitReason;
use std::{
    fs::{File, OpenOptions},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    time::Duration,
};

const STEP: Duration = Duration::from_millis(40);
const DOUBLINGS: u32 = 6;
const TURN: &str = ".traffic-wait-turn";
/// Slices a waiter spends on the turn lock before it polls without it.
const TURN_SLICES: u32 = 1 << DOUBLINGS;

pub(in crate::exec) struct Cadence {
    behind: u32,
    turn: Option<PathBuf>,
    held: Option<File>,
}

impl Cadence {
    pub(in crate::exec) fn new(socket: &Path) -> Self {
        Self {
            behind: 0,
            turn: socket
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(|parent| parent.join(TURN)),
            held: None,
        }
    }

    /// The delay before the next poll after a `QUEUED` reply.
    fn delay(&mut self, reason: WaitReason) -> Duration {
        if reason != WaitReason::Fifo {
            self.behind = 0;
            return STEP;
        }
        let delay = STEP * (1 << self.behind.min(DOUBLINGS));
        self.behind = self.behind.saturating_add(1);
        delay
    }

    /// Wait until this wrapper may poll again. The previous poll has been
    /// answered, so its turn ends here. Returns early once `cancelled` reports
    /// a signal; the caller's own cancellation check then ends the wait.
    pub(in crate::exec) fn pause(
        &mut self,
        reason: WaitReason,
        sleep: &dyn Fn(Duration),
        cancelled: &dyn Fn() -> bool,
    ) {
        self.held = None;
        let mut remaining = self.delay(reason);
        while !remaining.is_zero() {
            let slice = remaining.min(STEP);
            sleep(slice);
            remaining -= slice;
            if cancelled() {
                return;
            }
        }
        if reason != WaitReason::Fifo {
            return;
        }
        let Some(file) = self.turn.as_deref().and_then(open) else {
            return;
        };
        let mut waited = 0;
        let mut stamp = stamp(&file);
        // SAFETY: flock receives a live descriptor owned by `file`.
        while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            if std::io::Error::last_os_error().kind() != std::io::ErrorKind::WouldBlock {
                return;
            }
            // Another waiter took the turn since the last look: the queue is
            // moving, so the count starts again.
            let current = self::stamp(&file);
            if current != stamp {
                stamp = current;
                waited = 0;
            }
            // A holder that stopped, or whose own poll stalls, keeps the
            // lock. After the bound this waiter polls without it.
            if waited == TURN_SLICES {
                return;
            }
            sleep(STEP);
            waited += 1;
            if cancelled() {
                return;
            }
        }
        // Mark the hand-over for the waiters still counting.
        // SAFETY: futimens receives a live descriptor owned by `file`; a null
        // times pointer sets both times to now.
        unsafe { libc::futimens(file.as_raw_fd(), std::ptr::null()) };
        // Closing the descriptor, here or at exit, releases the lock.
        self.held = Some(file);
    }
}

/// The turn file's modification time, stamped by each new holder; `None`
/// when it cannot be read, which never restarts a count.
fn stamp(file: &File) -> Option<(i64, i64)> {
    let metadata = file.metadata().ok()?;
    Some((metadata.mtime(), metadata.mtime_nsec()))
}

/// The shared turn file: a regular file of this user, never followed or
/// created through a link. It holds no data and is never removed.
fn open(path: &Path) -> Option<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let metadata = file.metadata().ok()?;
    // SAFETY: geteuid has no preconditions.
    (metadata.is_file() && metadata.uid() == unsafe { libc::geteuid() }).then_some(file)
}

#[cfg(test)]
mod tests;
