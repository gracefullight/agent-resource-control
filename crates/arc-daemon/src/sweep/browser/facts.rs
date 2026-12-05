//! Filesystem and process facts of one agent-owned profile, read off the
//! writer (SRS 12.7): its canonical identity, a personal-root check, the
//! Chromium `SingletonLock` holder, the owner sessions' liveness, the
//! allocated bytes and every `(device, inode)` for the open-file and cwd
//! check (`project::remove::activity::unused`).
//!
//! A lock is never trusted alone: a lock naming a dead PID is stale and the
//! profile is decided by its identity and holders; a live holder is either
//! a verified managed child of an ended session (an orphan, terminated only
//! through `reaper::terminate`) or a protection.
use super::store::{Profile, RunningJob, Snapshot};
use crate::sweep::project::{
    identity::{Node, NodeState},
    remove::{activity, snapshot::FileId},
};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_ipc::{jobs::JobId, sweep::owned};
use arc_platform::footprint::{self, Bounds, Footprint};
use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Instant,
};

/// Personal browser roots relative to `HOME` (macOS, then Linux); the same
/// list the CLI recognizer refuses.
pub(super) const PERSONAL_ROOTS: [&str; 6] = [
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/Microsoft Edge",
    "Library/Application Support/Firefox",
    ".config/google-chrome",
    ".config/microsoft-edge",
    ".mozilla/firefox",
];
const LOCK: &str = "SingletonLock";
const MAX_ENTRIES: u64 = 200_000;
/// Checks of a reference before it counts as held, `HELD_WINDOW` apart.
const HELD_CHECKS: usize = 5;
const HELD_WINDOW: std::time::Duration = std::time::Duration::from_millis(100);

/// Who holds the profile's browser lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Lock {
    /// No lock, or one naming a PID that no longer exists.
    Free,
    /// A verified managed child whose owner session ended.
    Orphan { job: JobId, child: ProcessIdentity },
    /// A verified managed child of a live session.
    OwnerActive,
    /// Any other live or unverifiable holder.
    Held,
}

/// The decision inputs of one profile.
#[derive(Debug, Clone)]
pub(super) struct Facts {
    pub(super) state: NodeState,
    pub(super) lock: Lock,
    /// The protection, if any; `None` means eligible.
    pub(super) protection: Option<&'static str>,
    pub(super) bytes: Option<u64>,
}

pub(super) fn home() -> Option<PathBuf> {
    crate::sweep::project::home().map(PathBuf::from)
}

/// True when `path` is a personal root, inside one, or contains one.
pub(super) fn personal(path: &Path, home: Option<&Path>) -> bool {
    let Some(home) = home else {
        return false;
    };
    PERSONAL_ROOTS.iter().any(|relative| {
        let root = home.join(relative);
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        path.starts_with(&root) || root.starts_with(path)
    })
}

/// The personal roots that exist under `home`, canonical.
pub(super) fn personal_roots(home: Option<&Path>) -> Vec<Node> {
    let Some(home) = home else {
        return Vec::new();
    };
    PERSONAL_ROOTS
        .iter()
        .filter_map(|relative| {
            let path = std::fs::canonicalize(home.join(relative)).ok()?;
            let metadata = std::fs::symlink_metadata(&path).ok()?;
            let path = path.to_str()?.to_owned();
            metadata.is_dir().then(|| Node {
                path,
                device: metadata.dev(),
                inode: metadata.ino(),
            })
        })
        .collect()
}

/// `device:inode` -> the recorded node at `path`.
pub(super) fn node(path: &str, file: &str) -> Option<Node> {
    let (device, inode) = file.split_once(':')?;
    Some(Node {
        path: path.to_owned(),
        device: device.parse().ok()?,
        inode: inode.parse().ok()?,
    })
}

/// A live process at `pid`; an exited process (or a zombie awaiting its
/// parent's wait) holds no lock and no file. Unverifiable counts as live.
fn pid_alive(pid: u32) -> bool {
    let start = match arc_core::process_identity::process_start_time(pid) {
        Ok(start) => start,
        Err(error) => return error.raw_os_error() != Some(libc::ESRCH),
    };
    let Ok(boot_id) = arc_core::process_identity::boot_id() else {
        return true;
    };
    live(&ProcessIdentity {
        pid,
        start_token: start.to_string(),
        boot_id,
    })
}

/// The PID a Chromium `SingletonLock` names (`<host>-<pid>`), if any.
fn lock_pid(profile: &Path) -> Option<Result<u32, ()>> {
    let target = std::fs::read_link(profile.join(LOCK)).ok()?;
    let text = target.to_str().unwrap_or_default();
    Some(
        text.rsplit_once('-')
            .and_then(|(_, pid)| pid.parse::<u32>().ok())
            .filter(|pid| *pid > 0)
            .ok_or(()),
    )
}

/// Live means verified alive or not verifiable (fail closed).
pub(super) fn live(identity: &ProcessIdentity) -> bool {
    !matches!(
        probe_live(identity),
        IdentityStatus::Missing | IdentityStatus::Mismatch
    )
}

pub(super) fn lock(profile: &Path, running: &[RunningJob]) -> Lock {
    let pid = match lock_pid(profile) {
        None => return Lock::Free,
        Some(Err(())) => return Lock::Held,
        Some(Ok(pid)) => pid,
    };
    if !pid_alive(pid) {
        return Lock::Free;
    }
    let Some(job) = running.iter().find(|job| job.child.pid == pid) else {
        return Lock::Held;
    };
    if probe_live(&job.child) != IdentityStatus::VerifiedMatch {
        return Lock::Held;
    }
    match &job.session {
        Some(session) if probe_live(&job.observer) == IdentityStatus::VerifiedMatch => {
            if live(session) {
                Lock::OwnerActive
            } else {
                Lock::Orphan {
                    job: job.job_id.clone(),
                    child: job.child.clone(),
                }
            }
        }
        _ => Lock::Held,
    }
}

/// Every `(device, inode)` under `root` (not following symlinks, not leaving
/// its device); `None` when incomplete.
pub(super) fn file_ids(root: &Path, ids: &mut FileId, deadline: Instant) -> Option<()> {
    let metadata = std::fs::symlink_metadata(root).ok()?;
    let device = metadata.dev();
    let mut stack = vec![root.to_path_buf()];
    ids.insert((metadata.dev() as libc::dev_t, metadata.ino()));
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).ok()? {
            if Instant::now() >= deadline || ids.len() as u64 >= MAX_ENTRIES {
                return None;
            }
            let entry = entry.ok()?;
            let metadata = std::fs::symlink_metadata(entry.path()).ok()?;
            ids.insert((metadata.dev() as libc::dev_t, metadata.ino()));
            if metadata.is_dir() && metadata.dev() == device {
                stack.push(entry.path());
            }
        }
    }
    Some(())
}

/// Allocated bytes of the nodes that are present.
pub(super) fn bytes(nodes: &[&Node], deadline: Instant) -> Option<u64> {
    let mut total = 0u64;
    for node in nodes.iter().filter(|node| node.state() == NodeState::Same) {
        let bounds = Bounds {
            max_entries: MAX_ENTRIES,
            deadline,
        };
        match footprint::allocated_bytes(Path::new(&node.path), bounds) {
            Footprint::Complete(n) | Footprint::Partial(n) => total = total.saturating_add(n),
            Footprint::Unavailable => return None,
        }
    }
    Some(total)
}

/// No live process holds one of `ids` open, as cwd or mapped. A reference
/// must persist: a transient directory walk (an indexer, a backup, the job
/// footprint meter) or a process that exits or execs during the read is
/// re-checked a bounded number of times over a short window, and a
/// reference or unverifiable read seen on every check is never idle.
pub(super) fn unused(ids: &FileId, deadline: Instant) -> bool {
    for attempt in 0..HELD_CHECKS {
        if attempt > 0 {
            if Instant::now() + HELD_WINDOW >= deadline {
                return false;
            }
            std::thread::sleep(HELD_WINDOW);
        }
        if activity::unused(ids, deadline, &mut || {}) == Some(true) {
            return true;
        }
    }
    false
}

/// No live process holds a file, cwd or mapping inside the present nodes.
pub(super) fn idle(nodes: &[&Node], deadline: Instant) -> bool {
    let mut ids = FileId::default();
    for node in nodes.iter().filter(|node| node.state() == NodeState::Same) {
        if file_ids(Path::new(&node.path), &mut ids, deadline).is_none() {
            return false;
        }
    }
    ids.is_empty() || unused(&ids, deadline)
}

/// Decide one profile from fresh facts. The open-file check (`activity`)
/// runs at discovery; it is skipped while an orphan holder still runs (its
/// own files are expected open) and in the delete's revalidation, whose
/// removal repeats it on the staged tree before any purge.
pub(super) fn decide(
    profile: &Profile,
    snapshot: &Snapshot,
    home: Option<&Path>,
    deadline: Instant,
    activity: bool,
) -> Facts {
    let state = profile.node.state();
    let nodes: Vec<&Node> = std::iter::once(&profile.node)
        .chain(&profile.artifacts)
        .collect();
    let mut facts = Facts {
        state,
        lock: Lock::Free,
        protection: None,
        bytes: None,
    };
    let path = Path::new(&profile.node.path);
    facts.protection = if personal(path, home) {
        Some(owned::PROTECTION_PERSONAL_PROFILE)
    } else if !profile.agent_owned() {
        Some(owned::PROTECTION_OWNERSHIP_UNVERIFIED)
    } else if state != NodeState::Same
        || profile
            .artifacts
            .iter()
            .any(|node| node.state() == NodeState::Changed)
    {
        Some(owned::PROTECTION_PATH_CHANGED)
    } else {
        None
    };
    if state == NodeState::Same && activity {
        facts.bytes = bytes(&nodes, deadline);
    }
    if facts.protection.is_some() {
        return facts;
    }
    let active = profile.holders.iter().filter(|h| h.active()).count();
    if active > 0 {
        let owners = profile.owners.max(profile.holders.len());
        facts.protection = Some(if owners > 1 {
            owned::PROTECTION_SHARED_LEASE
        } else {
            owned::PROTECTION_OWNER_SESSION_ACTIVE
        });
        return facts;
    }
    facts.lock = lock(path, &snapshot.running);
    facts.protection = match facts.lock {
        Lock::Held => Some(owned::PROTECTION_LOCKED),
        Lock::OwnerActive => Some(owned::PROTECTION_OWNER_SESSION_ACTIVE),
        Lock::Orphan { .. } => None,
        Lock::Free if activity && !idle(&nodes, deadline) => Some(owned::PROTECTION_OPEN_FILE),
        Lock::Free => None,
    };
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_roots_their_contents_and_their_ancestors_are_personal() {
        let home = Path::new("/nonexistent-arc-home");
        let chrome = home.join("Library/Application Support/Google/Chrome");
        assert!(personal(&chrome, Some(home)));
        assert!(personal(&chrome.join("Default"), Some(home)));
        assert!(personal(&home.join("Library"), Some(home)));
        assert!(personal(
            &home.join(".config/microsoft-edge/Default"),
            Some(home)
        ));
        assert!(!personal(&home.join("agent/profile"), Some(home)));
        assert!(!personal(&home.join("agent/profile"), None));
        assert_eq!(node("/p", "3:9").map(|n| (n.device, n.inode)), Some((3, 9)));
        assert!(node("/p", "x").is_none());
    }
}
