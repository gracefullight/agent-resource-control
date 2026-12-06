//! Own the observed workload tree by verified identity, including orphans.
//!
//! On macOS a process is owned when its kernel unique creator ID is that of
//! an owned process, or when it holds the inherited marker descriptor, the read end of a pipe
//! whose write end is closed. A process that closes the marker and whose
//! creator exited before it was observed is no longer identified, regardless
//! of its session. Group membership and process age are not ownership
//! evidence. On Linux the supervisor is a child subreaper, so orphans stay
//! its descendants. A member is signalled only while its captured identity
//! still matches; no process group is ever signalled.
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use std::{
    collections::HashSet,
    io,
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

/// The descriptor the workload inherits as ownership evidence, if any.
pub(super) fn marker() -> io::Result<Option<OwnedFd>> {
    native::marker()
}

const LIMIT: usize = 4096;
const OWNED_LIMIT: usize = 1 << 16;
const TERMINATE_DEADLINE: Duration = Duration::from_secs(30);

struct Member {
    identity: ProcessIdentity,
    unique: u64,
}

/// The evidence an unadmitted process is checked against.
pub(super) struct Ownership {
    owned: HashSet<u64>,
    marker: Option<u64>,
}

pub(super) struct Tree {
    root: ProcessIdentity,
    members: Vec<Member>,
    ownership: Ownership,
    /// A supervisor process that is never part of the workload.
    excluded: Option<u32>,
}

impl Tree {
    /// `root` is this process's unreaped direct child, which inherited
    /// `marker` when one is supplied. `excluded` is never admitted.
    pub(super) fn new(
        root: ProcessIdentity,
        marker: Option<&OwnedFd>,
        excluded: Option<u32>,
    ) -> io::Result<Self> {
        native::prepare();
        let unique = native::unique_of(root.pid).ok_or_else(io::Error::last_os_error)?;
        if probe_live(&root) != IdentityStatus::VerifiedMatch {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(Self {
            root,
            members: Vec::new(),
            ownership: Ownership {
                owned: HashSet::from([unique]),
                marker: marker.and_then(native::handle),
            },
            excluded,
        })
    }

    fn live(member: &Member) -> bool {
        Self::status(member) == IdentityStatus::VerifiedMatch
    }

    fn status(member: &Member) -> IdentityStatus {
        match probe_live(&member.identity) {
            IdentityStatus::VerifiedMatch => match native::unique_of(member.identity.pid) {
                Some(unique) if unique == member.unique => IdentityStatus::VerifiedMatch,
                Some(_) => IdentityStatus::Mismatch,
                None => IdentityStatus::Indeterminate,
            },
            status => status,
        }
    }

    /// Admit a process only on ownership evidence bound to its identity.
    fn admit(&mut self, pid: u32) -> bool {
        if pid == self.root.pid
            || pid == std::process::id()
            || Some(pid) == self.excluded
            || self.members.len() >= LIMIT
            || self.members.iter().any(|m| m.identity.pid == pid)
        {
            return false;
        }
        let Some(unique) = native::owned(&self.ownership, pid) else {
            return false;
        };
        let Ok(identity) = ProcessIdentity::capture(pid) else {
            return false;
        };
        // The evidence and the captured identity describe the same process.
        if native::unique_of(pid) != Some(unique)
            || probe_live(&identity) != IdentityStatus::VerifiedMatch
        {
            return false;
        }
        if self.ownership.owned.len() < OWNED_LIMIT {
            self.ownership.owned.insert(unique);
        }
        self.members.push(Member { identity, unique });
        true
    }

    /// `full` scans every visible process for orphans of owned creators;
    /// otherwise only children of the root and live members are read.
    pub(super) fn refresh(&mut self, full: bool) {
        // Retain identities we cannot currently verify; uncertainty must not
        // be mistaken for proof that a previously observed member has exited.
        self.members.retain(|member| {
            !matches!(
                Self::status(member),
                IdentityStatus::Missing | IdentityStatus::Mismatch
            )
        });
        loop {
            let mut admitted = false;
            for pid in native::candidates(&self.root, &self.members, full) {
                admitted |= self.admit(pid);
            }
            if !admitted {
                return;
            }
        }
    }

    /// Forward `signal` to live owned descendants, newest first, then to the
    /// unreaped root, whose PID therefore cannot have been recycled. A
    /// `SIGSTOP` instead reaches the root first and then the descendants,
    /// oldest first (see [`Tree::order`]).
    pub(super) fn forward(&mut self, signal: i32) {
        self.forward_selected(signal, None);
    }

    /// The signal was sent to `group`. Current membership does not establish
    /// where a process was when the signal was delivered; in particular, an
    /// owned root that already left the group is not forwarded here.
    pub(super) fn forward_outside_group(&mut self, signal: i32, group: libc::pid_t) {
        self.forward_selected(signal, Some(group));
    }

    fn forward_selected(&mut self, signal: i32, delivered: Option<libc::pid_t>) {
        self.forward_with(signal, delivered, &mut |pid, signal| unsafe {
            libc::kill(pid, signal);
        });
    }

    /// Whether a forwarded `signal` reaches parents before their children.
    ///
    /// A stop goes top-down and a continue bottom-up, so no parent is running
    /// while a child it supervises is stopped by us. ARC's wrapper mirrors a
    /// stopped child by stopping itself when no `SIGCONT` is pending. Stopped
    /// by us between that check and its own `SIGSTOP`, it would take the
    /// continue as already consumed and then stop for good while its child
    /// ran to exit, so the observer waited forever. Stopping the wrapper
    /// first means it only sees its child's stop after both are continued,
    /// child first, when the child is running again.
    fn order(signal: i32) -> bool {
        signal == libc::SIGSTOP
    }

    fn forward_with(
        &mut self,
        signal: i32,
        delivered: Option<libc::pid_t>,
        kill: &mut dyn FnMut(i32, i32),
    ) {
        self.refresh(true);
        let top_down = Self::order(signal);
        let root = delivered.is_none().then_some(self.root.pid as i32);
        if top_down {
            if let Some(root) = root {
                kill(root, signal);
            }
        }
        let members: Vec<&Member> = if top_down {
            self.members.iter().collect()
        } else {
            self.members.iter().rev().collect()
        };
        for member in members {
            let pid = member.identity.pid as i32;
            if delivered.is_some_and(|group| unsafe { libc::getpgid(pid) } == group) {
                continue;
            }
            if Self::live(member) {
                kill(pid, signal);
            }
        }
        if !top_down {
            if let Some(root) = root {
                kill(root, signal);
            }
        }
    }

    /// Terminate identified survivors and report any unconfirmed cleanup.
    pub(super) fn terminate(&mut self) -> io::Result<()> {
        self.terminate_with_kill(&mut |pid| {
            if unsafe { libc::kill(pid as i32, libc::SIGKILL) } == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        })
    }

    /// Terminate with a supplied kill, for controlled failure fixtures.
    pub(super) fn terminate_with_kill(
        &mut self,
        kill: &mut dyn FnMut(u32) -> io::Result<()>,
    ) -> io::Result<()> {
        self.terminate_with(Instant::now() + TERMINATE_DEADLINE, kill)
    }

    fn terminate_with(
        &mut self,
        deadline: Instant,
        mut kill: impl FnMut(u32) -> io::Result<()>,
    ) -> io::Result<()> {
        loop {
            self.refresh(true);
            if self.members.is_empty() {
                return Ok(());
            }
            let mut failure = None;
            for member in &self.members {
                let pid = member.identity.pid;
                match Self::status(member) {
                    IdentityStatus::VerifiedMatch => {
                        if let Err(error) = kill(pid) {
                            // ESRCH may mean the process exited since the
                            // identity check; verify that before ignoring it.
                            if !matches!(
                                Self::status(member),
                                IdentityStatus::Missing | IdentityStatus::Mismatch
                            ) {
                                failure.get_or_insert_with(|| format!("PID {pid}: {error}"));
                            }
                        }
                    }
                    IdentityStatus::Indeterminate => {
                        failure.get_or_insert_with(|| {
                            format!("PID {pid}: identity could not be verified")
                        });
                    }
                    IdentityStatus::Missing | IdentityStatus::Mismatch => {}
                }
            }
            if let Some(detail) = failure {
                return Err(io::Error::other(format!(
                    "owned descendant cleanup incomplete: {detail}"
                )));
            }
            if Instant::now() >= deadline {
                let pids: Vec<_> = self.members.iter().map(|m| m.identity.pid).collect();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("owned descendant cleanup timed out; unresolved PIDs: {pids:?}"),
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[cfg(target_os = "macos")]
#[path = "tree_macos.rs"]
mod native;

#[cfg(all(test, target_os = "macos"))]
#[path = "tree_tests.rs"]
mod tests;

#[cfg(target_os = "linux")]
mod native {
    use super::{Member, Ownership, LIMIT};
    use arc_core::process_identity::ProcessIdentity;
    use std::{collections::HashSet, os::fd::OwnedFd};

    /// The subreaper already retains orphans; no marker is inherited.
    pub(super) fn marker() -> std::io::Result<Option<OwnedFd>> {
        Ok(None)
    }

    pub(super) fn handle(_marker: &OwnedFd) -> Option<u64> {
        None
    }

    /// Orphans of the workload are reparented to this observer.
    pub(super) fn prepare() {
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) };
    }

    pub(super) fn unique_of(_pid: u32) -> Option<u64> {
        Some(0)
    }

    /// Candidates are read only from this observer's own subtree.
    pub(super) fn owned(_ownership: &Ownership, _pid: u32) -> Option<u64> {
        Some(0)
    }

    pub(super) fn candidates(
        _root: &ProcessIdentity,
        _members: &[Member],
        _full: bool,
    ) -> Vec<u32> {
        let mut seen = HashSet::new();
        let mut frontier = vec![std::process::id()];
        let mut result = Vec::new();
        while let Some(pid) = frontier.pop() {
            for child in children(pid) {
                if seen.len() < LIMIT && seen.insert(child) {
                    result.push(child);
                    frontier.push(child);
                }
            }
        }
        result
    }

    fn children(pid: u32) -> Vec<u32> {
        let mut result = Vec::new();
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
            for task in tasks.flatten() {
                if let Ok(value) = std::fs::read_to_string(task.path().join("children")) {
                    result.extend(value.split_whitespace().filter_map(|p| p.parse().ok()));
                }
            }
        }
        result
    }
}
