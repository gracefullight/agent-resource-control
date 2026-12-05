//! Sentinel-based observation of signals sent to the observer's group.
use super::{launch, signals, watch_launch::Sentinel};
use std::os::fd::AsRawFd;

/// Uses a sentinel in the observer's group to help distinguish group signals
/// from observer-only signals. Overlapping deliveries remain ambiguous.
pub(super) struct Witness {
    pub(super) sentinel: Sentinel,
    seq: u8,
    consumed: [u32; 32],
}
impl Witness {
    pub(super) fn new(sentinel: Sentinel) -> Self {
        Self {
            sentinel,
            seq: 0,
            consumed: [0; 32],
        }
    }

    /// Whether the sentinel also received `signal`. When the observer publishes
    /// its delivery, the sentinel's handler may have run before its ping, but
    /// the count cannot reliably associate individual deliveries: group and
    /// observer-only signals can overlap, and standard signals can coalesce.
    /// A stopped or ended sentinel cannot answer: the
    /// signal is then forwarded, and while the root is also stopped a
    /// forwarded copy merges with a pending group copy.
    pub(super) fn group_delivered(&mut self, shared: &signals::State, signal: i32) -> bool {
        let Some(slot) = usize::try_from(signal)
            .ok()
            .filter(|slot| *slot < self.consumed.len())
        else {
            return false;
        };
        self.seq = self.seq.wrapping_add(1);
        let seq = self.seq;
        if launch::write_all(self.sentinel.ping.as_raw_fd(), &[seq]).is_err() {
            return false;
        }
        loop {
            let mut fd = libc::pollfd {
                fd: self.sentinel.ack.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            unsafe { libc::poll(&mut fd, 1, 10) };
            let mut echoed = [0u8; 64];
            let n = unsafe {
                libc::read(
                    self.sentinel.ack.as_raw_fd(),
                    echoed.as_mut_ptr().cast(),
                    echoed.len(),
                )
            };
            if n > 0 && echoed[..n as usize].contains(&seq) {
                break;
            }
            // Peek without consuming the state the main loop reaps.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let changed = unsafe {
                libc::waitid(
                    libc::P_PID,
                    self.sentinel.pid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WSTOPPED | libc::WNOHANG | libc::WNOWAIT,
                )
            } == 0
                && info.si_pid == self.sentinel.pid;
            if changed {
                return false;
            }
        }
        let seen = shared.witnessed(signal);
        if seen > self.consumed[slot] {
            self.consumed[slot] = seen;
            return true;
        }
        false
    }
}
