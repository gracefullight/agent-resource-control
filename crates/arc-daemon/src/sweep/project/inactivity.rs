//! The inactivity decision of SRS 12.14 (SWP-030): every condition must
//! hold, the first failed one names the protection reason, and `atime` is
//! never read. Process activity comes from native macOS process APIs:
//! the current user's processes (`proc_listpids`), each one's cwd
//! (`PROC_PIDVNODEPATHINFO`) and open vnode paths (`PROC_PIDLISTFDS` +
//! `PROC_PIDFDVNODEPATHINFO`), all identity-revalidated.
use super::{
    catalogue::Class,
    identity::{GroupIdentity, Node},
    scan,
};
use arc_ipc::sweep::project::{
    PROTECTION_ACTIVE_PROCESS, PROTECTION_OPEN_FILE, PROTECTION_OTHER_FILESYSTEM,
    PROTECTION_PATH_CHANGED, PROTECTION_RECENTLY_MODIFIED, PROTECTION_RECENT_GIT_ACTIVITY,
    PROTECTION_SCAN_INCOMPLETE,
};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

pub(crate) const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// The other processes' working directories and open files, read once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProcessActivity {
    pub(crate) cwds: Vec<PathBuf>,
    pub(crate) open: Vec<PathBuf>,
    observed: bool,
}
impl ProcessActivity {
    pub(crate) fn capture() -> Self {
        use arc_platform::{footprint::working_directory, open_files::open_paths, process_scan};
        let own = std::process::id();
        let mut activity = Self::default();
        for process in process_scan::scan().processes {
            if process.identity.pid == own {
                activity.observed = true;
                continue;
            }
            if let Some(cwd) = working_directory(&process.identity) {
                activity.cwds.push(cwd);
            }
            if let Some(paths) = open_paths(&process.identity) {
                activity.open.extend(paths);
            }
        }
        activity
    }
    pub(crate) fn cwd_inside(&self, dir: &Path) -> bool {
        self.cwds.iter().any(|cwd| cwd.starts_with(dir))
    }
    pub(crate) fn open_inside(&self, dir: &Path) -> bool {
        self.open.iter().any(|path| path.starts_with(dir))
    }
}

/// The readings one decision uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Inputs {
    pub(crate) now_ms: u64,
    pub(crate) days: u64,
    pub(crate) newest_mtime_ms: u64,
    pub(crate) complete: bool,
    pub(crate) git_activity_ms: Option<u64>,
    pub(crate) identity_intact: bool,
    pub(crate) same_filesystem: bool,
    pub(crate) active_process: bool,
    pub(crate) open_file: bool,
}

/// `None` when every inactivity condition holds; otherwise the reason.
pub(crate) fn protection(inputs: &Inputs) -> Option<&'static str> {
    let cutoff = inputs
        .now_ms
        .saturating_sub(inputs.days.saturating_mul(DAY_MS));
    if !inputs.same_filesystem {
        Some(PROTECTION_OTHER_FILESYSTEM)
    } else if !inputs.identity_intact {
        Some(PROTECTION_PATH_CHANGED)
    } else if !inputs.complete {
        Some(PROTECTION_SCAN_INCOMPLETE)
    } else if inputs.active_process {
        Some(PROTECTION_ACTIVE_PROCESS)
    } else if inputs.open_file {
        Some(PROTECTION_OPEN_FILE)
    } else if inputs
        .git_activity_ms
        .is_some_and(|git| git >= cutoff && inputs.newest_mtime_ms > git)
    {
        // Condition 2: recent Git activity and the tree changed after it.
        Some(PROTECTION_RECENT_GIT_ACTIVITY)
    } else if inputs.newest_mtime_ms >= cutoff {
        Some(PROTECTION_RECENTLY_MODIFIED)
    } else {
        None
    }
}

/// One candidate with its evidence and decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Evaluation {
    pub(crate) class: Class,
    pub(crate) identity: GroupIdentity,
    pub(crate) newest_mtime_ms: u64,
    pub(crate) git_activity: Option<(u64, &'static str)>,
    pub(crate) estimated_bytes: u64,
    pub(crate) protection: Option<&'static str>,
}

/// What one walk of every member found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TreeFacts {
    pub(crate) newest_mtime_ms: u64,
    pub(crate) complete: bool,
    pub(crate) protection: Option<&'static str>,
}

/// The decision for one candidate group from the given tree facts.
pub(crate) fn decide(
    class: Class,
    identity: &GroupIdentity,
    activity: &ProcessActivity,
    now_ms: u64,
    git_activity: Option<(u64, &'static str)>,
    tree: TreeFacts,
) -> Option<&'static str> {
    let same_filesystem = identity
        .members
        .iter()
        .all(|member| member.device == identity.root.device);
    decision(
        class,
        identity,
        activity,
        now_ms,
        git_activity,
        same_filesystem,
        same_filesystem && identity.intact(),
        tree,
    )
}

#[allow(clippy::too_many_arguments)]
fn decision(
    class: Class,
    identity: &GroupIdentity,
    activity: &ProcessActivity,
    now_ms: u64,
    git_activity: Option<(u64, &'static str)>,
    same_filesystem: bool,
    identity_intact: bool,
    tree: TreeFacts,
) -> Option<&'static str> {
    let members = |check: &dyn Fn(&Path) -> bool| {
        identity
            .members
            .iter()
            .any(|member: &Node| check(Path::new(&member.path)))
    };
    let inputs = Inputs {
        now_ms,
        days: class.days(),
        newest_mtime_ms: tree.newest_mtime_ms,
        complete: activity.observed && tree.complete,
        git_activity_ms: git_activity.map(|(at, _)| at),
        identity_intact,
        same_filesystem,
        active_process: activity.cwd_inside(Path::new(&identity.repository)),
        open_file: members(&|path| activity.open_inside(path)),
    };
    tree.protection.or_else(|| protection(&inputs))
}

/// Read every condition for one candidate group now. `git_activity` is the
/// repository's last Git activity, read once per repository by the caller
/// (it is the same for every candidate of that repository).
pub(crate) fn evaluate(
    class: Class,
    identity: GroupIdentity,
    activity: &ProcessActivity,
    now_ms: u64,
    deadline: Instant,
    with_size: bool,
    git_activity: Option<(u64, &'static str)>,
) -> Evaluation {
    let same_filesystem = identity
        .members
        .iter()
        .all(|member| member.device == identity.root.device);
    let identity_intact = same_filesystem && identity.intact();
    let mut tree = TreeFacts {
        newest_mtime_ms: 0,
        complete: true,
        protection: None,
    };
    if identity_intact {
        for member in &identity.members {
            let stats = scan::tree_stats(member, deadline);
            tree.newest_mtime_ms = tree.newest_mtime_ms.max(stats.newest_mtime_ms);
            tree.complete &= stats.complete;
            tree.protection = tree.protection.or(stats.protection);
        }
    }
    let protection = decision(
        class,
        &identity,
        activity,
        now_ms,
        git_activity,
        same_filesystem,
        identity_intact,
        tree,
    );
    let estimated_bytes = if with_size && identity_intact {
        scan::estimated_bytes(&identity.members, deadline)
    } else {
        0
    };
    Evaluation {
        class,
        newest_mtime_ms: tree.newest_mtime_ms,
        git_activity,
        estimated_bytes,
        protection,
        identity,
    }
}

/// The Activity evidence sentence: tree mtime and Git activity ages.
pub(crate) fn evidence(evaluation: &Evaluation, now_ms: u64) -> String {
    let days = |at: u64| now_ms.saturating_sub(at) / DAY_MS;
    let mut text = format!("tree mtime {} days ago", days(evaluation.newest_mtime_ms));
    match evaluation.git_activity {
        Some((at, source)) => text.push_str(&format!("; Git {source} {} days ago", days(at))),
        None => text.push_str("; no Git activity recorded"),
    }
    text
}
