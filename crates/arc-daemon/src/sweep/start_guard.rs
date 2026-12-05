//! Orders new destructive starts against the committed Governor switch
//! (SAFE-013).
//!
//! The Governor Set holds the exclusive guard from before its writer
//! transaction through COMMIT and publication of the committed master switch
//! ([`exclusive`], called by `db_worker::governor::execution`). A start holds
//! a [`Permit`] through one first Project rename, the first irreversible
//! unlink of a Project purge, one destructive Docker spawn or one Reaper
//! action request write. So an OFF that commits before a start is seen by
//! that start, and a start that holds a permit completes its
//! effect before a later OFF commits. Traversal, writer waits, recursive
//! removal after the start, child completion and wrapper reply waits are
//! outside the permit; already-started work keeps its outcome recording.
//!
//! Until the committed switch has been read on the writer ([`load`]), no
//! permit is granted. Every start path loads it in the writer step that
//! precedes the start, so the first start after boot follows the committed
//! state, and every later commit republishes it.
use std::{
    io,
    path::PathBuf,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Committed {
    /// Not yet read on the writer since boot: no start is admitted.
    Unknown,
    On,
    Off,
}

struct State {
    committed: Committed,
    starts: usize,
    exclusive: bool,
    /// Starts waiting for a pending commit to be published.
    waiting: usize,
}

struct Guard {
    state: Mutex<State>,
    changed: Condvar,
}

impl Guard {
    const fn new(committed: Committed) -> Self {
        Self {
            state: Mutex::new(State {
                committed,
                starts: 0,
                exclusive: false,
                waiting: 0,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn begin(&'static self) -> Option<Permit> {
        let mut state = self.lock();
        // A pending commit is published first: no start overtakes it.
        if state.exclusive {
            state.waiting += 1;
            while state.exclusive {
                state = self.wait(state);
            }
            state.waiting -= 1;
        }
        if state.committed != Committed::On {
            return None;
        }
        state.starts += 1;
        Some(Permit(self))
    }

    fn exclusive(&'static self) -> Exclusive {
        let mut state = self.lock();
        while state.exclusive {
            state = self.wait(state);
        }
        state.exclusive = true;
        // Starts already holding a permit finish their single effect first.
        while state.starts > 0 {
            state = self.wait(state);
        }
        Exclusive(self)
    }

    fn publish(&self, enabled: bool) {
        self.lock().committed = if enabled {
            Committed::On
        } else {
            Committed::Off
        };
    }

    fn load_with(&self, read: impl FnOnce() -> Option<bool>) {
        let mut state = self.lock();
        if state.committed == Committed::Unknown {
            if let Some(enabled) = read() {
                state.committed = if enabled {
                    Committed::On
                } else {
                    Committed::Off
                };
            }
        }
    }

    fn is_on(&self) -> bool {
        self.lock().committed == Committed::On
    }

    fn loaded(&self) -> bool {
        self.lock().committed != Committed::Unknown
    }
}

#[cfg(not(test))]
static GUARD: Guard = Guard::new(Committed::Unknown);
// The bin's unit tests share one process: Governor writer tests commit OFF
// concurrently with removal tests that start effects. There, starts keep the
// default ON and writer publication goes to a private guard; the ordering
// itself is covered on private guards and by the production-path tests.
#[cfg(test)]
static GUARD: Guard = Guard::new(Committed::On);

/// The guard the writer publishes to.
fn writer() -> &'static Guard {
    #[cfg(test)]
    {
        static WRITER: Guard = Guard::new(Committed::Unknown);
        &WRITER
    }
    #[cfg(not(test))]
    {
        &GUARD
    }
}

/// Held while one destructive effect starts. `Send`, so it may be held over
/// one bounded write on the async runtime.
pub(crate) struct Permit(&'static Guard);

impl Drop for Permit {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.starts -= 1;
        if state.starts == 0 {
            self.0.changed.notify_all();
        }
    }
}

/// A permit, or `None` when the committed Governor master switch is OFF (or
/// not yet loaded). Waits while a switch commit is being published.
pub(crate) fn begin() -> Option<Permit> {
    GUARD.begin()
}

/// Held by the writer from before a switch transaction until its committed
/// state is published; no start begins meanwhile.
pub(crate) struct Exclusive(&'static Guard);

impl Exclusive {
    /// Publish the master switch as committed by this writer.
    pub(crate) fn publish(&self, enabled: bool) {
        self.0.publish(enabled);
    }
}

impl Drop for Exclusive {
    fn drop(&mut self) {
        self.0.lock().exclusive = false;
        self.0.changed.notify_all();
    }
}

/// Exclusive access for one switch commit, after every outstanding start.
pub(crate) fn exclusive() -> Exclusive {
    writer().exclusive()
}

/// Load the committed master switch once, on the single writer. A failed
/// read keeps starts refused; later commits publish through [`exclusive`].
pub(crate) fn load(connection: &rusqlite::Connection) {
    writer().load_with(|| {
        arc_storage::governor::get_switch(connection)
            .ok()
            .map(|switch| switch.enabled)
    });
}

/// Whether the committed state is known on this daemon.
pub(crate) fn loaded() -> bool {
    GUARD.loaded()
}

/// A non-binding read for recording a refusal before any claim; the start
/// itself is decided by [`begin`].
pub(crate) fn is_on() -> bool {
    GUARD.is_on()
}

/// Fixture markers are scoped by effect and shared across fixture daemons.
#[derive(Clone, Copy)]
pub(crate) enum Point {
    Project,
    DockerDelete,
    DockerPrune,
    ReaperTerm,
    ReaperKill,
    /// Owned-resources contract: Lane A's Worktree removal start.
    #[allow(dead_code)] // wave 2 (Lane A) constructs it
    WorktreeDelete,
    /// Owned-resources contract: Lane B's browser profile removal start.
    #[allow(dead_code)] // wave 2 (Lane B) constructs it
    BrowserDelete,
    /// Conversation-cache contract: Lane A's conversation record delete start.
    #[allow(dead_code)] // wave 2 (Lane A) constructs it
    ConversationDelete,
    /// Conversation-cache contract: Lane B's cache removal start.
    #[allow(dead_code)] // wave 2 (Lane B) constructs it
    CacheDelete,
}

impl Point {
    fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::DockerDelete => "docker-delete",
            Self::DockerPrune => "docker-prune",
            Self::ReaperTerm => "reaper-term",
            Self::ReaperKill => "reaper-kill",
            Self::WorktreeDelete => "worktree-delete",
            Self::BrowserDelete => "browser-delete",
            Self::ConversationDelete => "conversation-delete",
            Self::CacheDelete => "cache-delete",
        }
    }
}

const ENV: &str = "ARC_SWEEP_START_BARRIER";
const WATCHDOG: Duration = Duration::from_secs(60);
const INTERVAL: Duration = Duration::from_millis(5);

struct Barrier {
    released: PathBuf,
    deadline: Instant,
}

impl Barrier {
    fn open(point: Point) -> io::Result<Option<Self>> {
        let Some(dir) = std::env::var_os(ENV).map(PathBuf::from) else {
            return Ok(None);
        };
        if !dir.is_absolute() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, ENV));
        }
        let name = point.name();
        // Waiting happens after the writer gate and before taking a permit.
        std::fs::write(dir.join(format!("{name}.reached")), [])?;
        Ok(Some(Self {
            released: dir.join(format!("{name}.release")),
            deadline: Instant::now() + WATCHDOG,
        }))
    }

    fn released(&self) -> io::Result<bool> {
        if self.released.try_exists()? {
            return Ok(true);
        }
        if Instant::now() >= self.deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, ENV));
        }
        Ok(false)
    }
}

pub(crate) fn wait_blocking(point: Point) -> io::Result<()> {
    if let Some(barrier) = Barrier::open(point)? {
        while !barrier.released()? {
            std::thread::sleep(INTERVAL);
        }
    }
    Ok(())
}

pub(crate) async fn wait(point: Point) -> io::Result<()> {
    if let Some(barrier) = Barrier::open(point)? {
        while !barrier.released()? {
            tokio::time::sleep(INTERVAL).await;
        }
    }
    Ok(())
}

/// The ordering of starts against switch commits, on private guards (the
/// process-wide guard is shared by every unit test of this binary).
#[cfg(test)]
mod tests {
    use super::{Committed, Guard, State};
    use std::{
        sync::{mpsc, MutexGuard},
        thread,
        time::{Duration, Instant},
    };

    fn guard(committed: Committed) -> &'static Guard {
        Box::leak(Box::new(Guard::new(committed)))
    }

    /// Wait (60 s watchdog) until `observe` holds on the guard's state.
    fn until(guard: &Guard, label: &str, observe: impl Fn(&MutexGuard<'_, State>) -> bool) {
        let end = Instant::now() + Duration::from_secs(60);
        while !observe(&guard.lock()) {
            assert!(Instant::now() < end, "{label}: 60 s watchdog expired");
            thread::yield_now();
        }
    }

    #[test]
    fn nothing_starts_before_the_committed_switch_is_loaded() {
        let guard = guard(Committed::Unknown);
        assert!(guard.begin().is_none());
        assert!(!guard.loaded());
        // A failed read keeps starts refused.
        guard.load_with(|| None);
        assert!(guard.begin().is_none());
        guard.load_with(|| Some(true));
        assert!(guard.begin().is_some());
        // Loading never overrides a published commit.
        guard.load_with(|| Some(false));
        assert!(guard.is_on());
    }

    #[test]
    fn a_committed_off_refuses_new_starts_and_on_admits_the_next() {
        let guard = guard(Committed::On);
        guard.exclusive().publish(false);
        assert!(guard.begin().is_none());
        assert!(!guard.is_on());
        guard.exclusive().publish(true);
        assert!(guard.begin().is_some());
    }

    #[test]
    fn a_commit_waits_for_a_started_effect_and_later_starts_wait_for_it() {
        let guard = guard(Committed::On);
        let permit = guard.begin().unwrap();
        let (published, commit) = mpsc::channel();
        let writer = thread::spawn(move || {
            let exclusive = guard.exclusive();
            exclusive.publish(false);
            published.send(()).unwrap();
        });
        // The writer holds the commit position and waits for the started
        // effect: nothing is published while the permit is held.
        until(guard, "writer waits for the started effect", |state| {
            state.exclusive && state.starts == 1
        });
        assert!(commit.try_recv().is_err());
        assert!(guard.lock().committed == Committed::On);
        // A start requested now waits behind the pending commit.
        let (started, start) = mpsc::channel();
        let later = thread::spawn(move || started.send(guard.begin().is_some()).unwrap());
        until(guard, "later start waits for the commit", |state| {
            state.waiting == 1
        });
        assert!(start.try_recv().is_err());
        assert!(commit.try_recv().is_err());
        drop(permit);
        commit.recv_timeout(Duration::from_secs(60)).unwrap();
        // The waiting start sees the published OFF.
        assert!(!start.recv_timeout(Duration::from_secs(60)).unwrap());
        writer.join().unwrap();
        later.join().unwrap();
        assert_eq!(guard.lock().waiting, 0);
    }
}
