//! Filesystem readings of one Worktree, taken off the writer: its canonical
//! identity (reusing the project sweep's `identity::Node`), the newest
//! mtime in its tree, its Git activity, and its allocated bytes. `atime` is
//! never read and no symlink is followed.
use crate::sweep::project::identity::{Node, NodeState};
use arc_platform::footprint::{self, Bounds, Footprint};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// Entries one mtime walk reads at most.
const MAX_ENTRIES: u64 = footprint::MAX_ENTRIES;

/// `path` with its parent resolved and its final component kept, so a
/// final symlink is named, never followed.
pub(super) fn canonical_entry(path: &Path) -> Option<PathBuf> {
    let parent = fs::canonicalize(path.parent()?).ok()?;
    Some(parent.join(path.file_name()?))
}

/// The `device:inode` of a real directory at its canonical path.
pub(super) fn file_identity(path: &Path) -> Option<String> {
    let metadata = fs::symlink_metadata(path).ok()?;
    let canonical = fs::canonicalize(path).ok()?;
    (metadata.file_type().is_dir() && canonical == path)
        .then(|| format!("{}:{}", metadata.dev(), metadata.ino()))
}

/// The recorded object as a project-sweep identity node.
pub(super) fn node(path: &str, identity: &str) -> Option<Node> {
    let (device, inode) = identity.split_once(':')?;
    Some(Node {
        path: path.to_owned(),
        device: device.parse().ok()?,
        inode: inode.parse().ok()?,
    })
}

/// What the recorded object looks like now; an unreadable record is changed.
pub(super) fn state(path: &str, identity: &str) -> NodeState {
    node(path, identity).map_or(NodeState::Changed, |node| node.state())
}

fn ms(time: std::io::Result<SystemTime>) -> Option<u64> {
    let since = time.ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// The newest mtime in the tree, or `None` when the walk was incomplete
/// (a bound hit or an unreadable entry): the age is then not proven.
pub(super) fn newest_mtime_ms(root: &Path, deadline: Instant) -> Option<u64> {
    let device = fs::symlink_metadata(root).ok()?.dev();
    let mut newest = 0;
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0u64;
    while let Some(path) = stack.pop() {
        seen += 1;
        if seen > MAX_ENTRIES || Instant::now() >= deadline {
            return None;
        }
        let metadata = fs::symlink_metadata(&path).ok()?;
        newest = newest.max(ms(metadata.modified())?);
        if metadata.file_type().is_dir() && metadata.dev() == device {
            for entry in fs::read_dir(&path).ok()? {
                stack.push(entry.ok()?.path());
            }
        }
    }
    Some(newest)
}

/// The worktree's administrative directory, named by its `.git` file.
pub(super) fn admin_dir(worktree: &Path) -> Option<PathBuf> {
    let marker = worktree.join(".git");
    if !fs::symlink_metadata(&marker).ok()?.file_type().is_file() {
        return None;
    }
    let text = fs::read_to_string(&marker).ok()?;
    let target = text.lines().next()?.strip_prefix("gitdir: ")?;
    Some(worktree.join(target))
}

/// The newest Git activity of the worktree: its HEAD, index and HEAD reflog.
pub(super) fn git_activity_ms(admin: &Path) -> Option<u64> {
    ["HEAD", "index", "logs/HEAD"]
        .iter()
        .filter_map(|name| ms(fs::symlink_metadata(admin.join(name)).and_then(|m| m.modified())))
        .max()
}

/// Allocated bytes under `path` (0 when it is gone) and whether every entry
/// was counted.
pub(super) fn allocated(path: &Path, deadline: Instant) -> (u64, bool) {
    if fs::symlink_metadata(path).is_err() {
        return (0, true);
    }
    let bounds = Bounds {
        max_entries: MAX_ENTRIES,
        deadline,
    };
    match footprint::allocated_bytes(path, bounds) {
        Footprint::Complete(bytes) => (bytes, true),
        Footprint::Partial(bytes) => (bytes, false),
        Footprint::Unavailable => (0, false),
    }
}

/// The worktree directory and its administrative directory together: what
/// one `git worktree remove` reclaims.
pub(super) fn reclaimable(worktree: &Path, admin: Option<&Path>, deadline: Instant) -> (u64, bool) {
    let (tree, complete) = allocated(worktree, deadline);
    let (meta, meta_complete) = admin.map_or((0, true), |admin| allocated(admin, deadline));
    (tree.saturating_add(meta), complete && meta_complete)
}
