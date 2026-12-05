//! Lock-free signal handoff between the observer, supervisor, sentinel and
//! gated root.
use std::{
    io,
    ptr::NonNull,
    sync::atomic::{AtomicI32, AtomicU32, Ordering},
};

const FINISHED: u32 = 1 << 31;
/// Set by the gated root when it commits to executing the workload.
const EXECUTING: u32 = 1 << 30;
const READER: u32 = 1 << 8;
const SIGNAL_MASK: u32 = 0xff;
const READERS: u32 = !(FINISHED | EXECUTING | SIGNAL_MASK);
const WITNESS_SLOTS: usize = 32;

pub(super) struct State {
    // One word linearizes completion, cancellation, the root's launch
    // commitment and in-flight readers.
    phase: AtomicU32,
    supervisor: AtomicI32,
    /// Forwarded signals received by the sentinel in the observer's group.
    witnessed: [AtomicU32; WITNESS_SLOTS],
}

impl State {
    /// Publish the supervisor PID. A handler on another thread can record a
    /// cancellation after the fork but before this store; it then sees no
    /// supervisor and cannot resume one a group stop caught before its fork.
    /// The handler records the signal before loading the PID, and this store
    /// precedes the signal load; in the single SeqCst order at least one side
    /// sends the SIGCONT. Both may: a second SIGCONT to a running supervisor
    /// is harmless, and `pid` is an unreaped child, so it cannot be reused.
    pub(super) fn supervisor(&self, pid: i32) {
        self.supervisor.store(pid, Ordering::SeqCst);
        if pid > 0 && self.phase.load(Ordering::SeqCst) & SIGNAL_MASK != 0 {
            unsafe { libc::kill(pid, libc::SIGCONT) };
        }
    }

    pub(super) fn cancelled(&self) -> Option<i32> {
        let signal = (self.phase.load(Ordering::SeqCst) & SIGNAL_MASK) as i32;
        (signal > 0).then_some(signal)
    }

    pub(super) fn finish(&self) {
        self.phase.fetch_or(FINISHED, Ordering::SeqCst);
    }

    pub(super) fn quiescent(&self) -> bool {
        self.phase.load(Ordering::SeqCst) & READERS == 0
    }

    /// The gated root's logical launch decision and the first recorded
    /// cancellation update one word. Cancellation recorded first prevents the
    /// decision, but this does not synchronize cancellation with exec itself:
    /// a later cancellation can still precede the first instruction, especially
    /// if the caller's inherited mask blocks the signal. Signal-safe.
    pub(super) fn begin_exec(&self) -> Option<i32> {
        let mut phase = self.phase.load(Ordering::SeqCst);
        loop {
            let signal = (phase & SIGNAL_MASK) as i32;
            if signal > 0 {
                return Some(signal);
            }
            match self.phase.compare_exchange_weak(
                phase,
                phase | EXECUTING,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return None,
                Err(actual) => phase = actual,
            }
        }
    }

    /// Record a forwarded signal the sentinel received. Signal-safe.
    pub(super) fn witness(&self, signal: i32) {
        if let Some(slot) = usize::try_from(signal)
            .ok()
            .and_then(|i| self.witnessed.get(i))
        {
            slot.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// How many times the sentinel has received `signal`.
    pub(super) fn witnessed(&self, signal: i32) -> u32 {
        usize::try_from(signal)
            .ok()
            .and_then(|i| self.witnessed.get(i))
            .map_or(0, |slot| slot.load(Ordering::SeqCst))
    }

    /// A handler admitted before finish records the cancellation, resumes a
    /// supervisor stopped before its fork, and publishes the signal to it. A
    /// handler admitted afterwards does nothing, so completion and cleanup
    /// use the same boundary. The handler never signals the workload: the
    /// supervisor uses the sentinel to decide whether it reached the group;
    /// that inference can be wrong for concurrent deliveries or group changes.
    /// No handler waits for another process or holds a process-shared lock.
    pub(super) fn receive(&self, signal: i32, cancel_fd: i32) {
        let mut phase = self.phase.load(Ordering::SeqCst);
        loop {
            if phase & FINISHED != 0 || phase & READERS == READERS {
                return;
            }
            match self.phase.compare_exchange_weak(
                phase,
                phase + READER,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break,
                Err(actual) => phase = actual,
            }
        }
        #[cfg(test)]
        test_pause();
        // Record first: the gated root's launch decision reads this word.
        let mut phase = self.phase.load(Ordering::SeqCst);
        loop {
            let next = if phase & SIGNAL_MASK == 0 {
                phase | signal as u32
            } else {
                phase
            };
            match self
                .phase
                .compare_exchange_weak(phase, next, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => break,
                Err(actual) => phase = actual,
            }
        }
        let supervisor = self.supervisor.load(Ordering::SeqCst);
        if supervisor > 0 {
            // A group stop may have stopped the supervisor before its fork.
            unsafe { libc::kill(supervisor, libc::SIGCONT) };
        }
        if cancel_fd >= 0 {
            let byte = signal as u8;
            unsafe { libc::write(cancel_fd, (&byte as *const u8).cast(), 1) };
        }
        // The pipe and PID references remain pinned through the write.
        self.phase.fetch_sub(READER, Ordering::SeqCst);
    }
}

// Signal-safe fixture hook: test the death of an observer while a handler is
// in flight. Production handlers never wait here.
#[cfg(test)]
static PAUSE_NOTIFY: AtomicI32 = AtomicI32::new(-1);
#[cfg(test)]
static PAUSE_HOLD: AtomicI32 = AtomicI32::new(-1);
#[cfg(test)]
pub(super) fn set_test_pause(notify: i32, hold: i32) {
    PAUSE_NOTIFY.store(notify, Ordering::SeqCst);
    PAUSE_HOLD.store(hold, Ordering::SeqCst);
}
#[cfg(test)]
fn test_pause() {
    let notify = PAUSE_NOTIFY.load(Ordering::SeqCst);
    let hold = PAUSE_HOLD.load(Ordering::SeqCst);
    if notify >= 0 && hold >= 0 {
        let mut byte = 1u8;
        unsafe {
            libc::write(notify, (&byte as *const u8).cast(), 1);
            libc::read(hold, (&mut byte as *mut u8).cast(), 1);
        }
    }
}

/// Anonymous shared memory remains the same object across both forks.
pub(super) struct Mapping(NonNull<State>);
impl Mapping {
    pub(super) fn new() -> io::Result<Self> {
        let size = std::mem::size_of::<State>();
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED | libc::MAP_ANON,
                -1,
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let ptr = NonNull::new(ptr.cast::<State>()).ok_or_else(io::Error::last_os_error)?;
        unsafe {
            ptr.as_ptr().write(State {
                phase: AtomicU32::new(0),
                supervisor: AtomicI32::new(0),
                witnessed: std::array::from_fn(|_| AtomicU32::new(0)),
            })
        };
        Ok(Self(ptr))
    }

    pub(super) fn as_ptr(&self) -> *mut State {
        self.0.as_ptr()
    }
    pub(super) fn state(&self) -> &State {
        unsafe { self.0.as_ref() }
    }
}

// A signal handler on another thread can have loaded the pointer just before
// dispositions are restored. Keep this one page mapped until the short-lived
// CLI process exits; unmapping here would make that handler's load unsafe.

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A cancellation recorded before the observer publishes the PID of a
    /// supervisor that a group stop caught still resumes that supervisor.
    #[test]
    fn a_cancellation_before_the_pid_is_published_still_resumes_the_supervisor() {
        let mapping = Mapping::new().unwrap();
        let state = mapping.state();
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0);
        if pid == 0 {
            unsafe {
                libc::raise(libc::SIGSTOP);
                libc::_exit(0);
            }
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        let wait = |options: i32| loop {
            let mut status = 0;
            let result = unsafe { libc::waitpid(pid, &mut status, options | libc::WNOHANG) };
            assert!(result >= 0);
            if result == pid {
                break status;
            }
            if Instant::now() >= deadline {
                unsafe { libc::kill(pid, libc::SIGKILL) };
                unsafe { libc::waitpid(pid, &mut status, 0) };
                panic!("the stopped supervisor was never resumed");
            }
            std::thread::yield_now();
        };
        assert!(libc::WIFSTOPPED(wait(libc::WUNTRACED)));
        // The handler runs while no supervisor is published yet.
        state.receive(libc::SIGTERM, -1);
        assert_eq!(state.cancelled(), Some(libc::SIGTERM));
        state.supervisor(pid);
        let status = wait(0);
        assert!(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0);
    }
}
