//! Removal of one recorded directory (a profile or a session's artifact
//! directory) and its restart check (SRS 12.7, 12.11, SWP-018).
//!
//! The project vault path does not fit a browser profile: its catalogue
//! keeps any tree holding `*.db` or `*.sqlite` files, which Chromium and
//! Firefox profiles always contain, and it stages relative to a registered
//! root. This path reuses the project's identity [`Node`] and its open-file,
//! cwd and mapping check (`remove::activity::unused`):
//!
//! 1. the canonical path still names the recorded `(device, inode)`;
//! 2. under a start permit (SAFE-013) it is renamed, in its own parent, to
//!    a staging name derived from its inode, and the staged entry must be
//!    the same directory;
//! 3. no live process holds a file, cwd or mapping inside it (else it is
//!    renamed back);
//! 4. its allocated bytes are measured and the staged tree is purged; the
//!    original and staged names must both be gone.
//!
//! After a crash the staged entry is found again by its name and identity,
//! so an interrupted purge resumes and a replaced target is never touched.
use super::facts;
use crate::sweep::{
    project::{
        identity::{Node, NodeState},
        remove::snapshot::FileId,
    },
    start_guard,
};
use arc_ipc::sweep::owned;
use arc_platform::footprint::{self, Bounds, Footprint};
use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Instant,
};

const STAGE_PREFIX: &str = ".arc-browser-removal-";

/// How one directory's removal ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Removal {
    /// Gone, with the measured allocated bytes freed.
    Removed(u64),
    /// Nothing was deleted: the reason.
    Protected(&'static str),
    /// A delete error after `reclaimed` bytes.
    Failed { code: &'static str, reclaimed: u64 },
}

/// Where a recorded directory is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// At its path with its identity.
    Present,
    /// Only its staged entry is left (an interrupted purge).
    Staged,
    /// Neither its path nor a staged entry exists.
    Gone,
    /// Its path names another object, or its parent moved.
    Changed,
}

fn staged_path(node: &Node) -> Option<PathBuf> {
    let parent = Path::new(&node.path).parent()?;
    Some(parent.join(format!("{STAGE_PREFIX}{}-{}", node.device, node.inode)))
}

fn same(path: &Path, node: &Node) -> Option<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(m) => Some(m.is_dir() && m.dev() == node.device && m.ino() == node.inode),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(false),
    }
}

/// The current place of `node` (the restart verifier's read).
pub(super) fn place(node: &Node) -> Place {
    let staged = staged_path(node).and_then(|path| same(&path, node));
    match (node.state(), staged) {
        (_, Some(false)) => Place::Changed,
        (NodeState::Same, None) => Place::Present,
        (NodeState::Gone, Some(true)) => Place::Staged,
        (NodeState::Gone, None) => Place::Gone,
        _ => Place::Changed,
    }
}

fn idle(path: &Path, deadline: Instant) -> bool {
    let mut ids = FileId::default();
    facts::file_ids(path, &mut ids, deadline).is_some() && facts::unused(&ids, deadline)
}

/// Remove one recorded directory (present or already staged).
pub(super) fn remove(node: &Node, deadline: Instant) -> Removal {
    let Some(staged) = staged_path(node) else {
        return Removal::Protected(owned::PROTECTION_PATH_CHANGED);
    };
    match place(node) {
        Place::Gone => return Removal::Removed(0),
        Place::Changed => return Removal::Protected(owned::PROTECTION_PATH_CHANGED),
        Place::Staged => {}
        Place::Present => {
            let original = Path::new(&node.path);
            // The rename is this delete's first effect (SAFE-013).
            let Some(permit) = start_guard::begin() else {
                return Removal::Protected("governor off");
            };
            let renamed = std::fs::rename(original, &staged);
            drop(permit);
            if renamed.is_err() {
                return Removal::Failed {
                    code: "STAGE_FAILED",
                    reclaimed: 0,
                };
            }
            if same(&staged, node) != Some(true) {
                let _ = std::fs::rename(&staged, original);
                return Removal::Protected(owned::PROTECTION_PATH_CHANGED);
            }
        }
    }
    if !idle(&staged, deadline) {
        let original = Path::new(&node.path);
        if std::fs::symlink_metadata(original).is_err()
            && std::fs::rename(&staged, original).is_ok()
        {
            return Removal::Protected(owned::PROTECTION_OPEN_FILE);
        }
        return Removal::Failed {
            code: "STAGED_IN_USE",
            reclaimed: 0,
        };
    }
    let bounds = Bounds {
        max_entries: footprint::MAX_ENTRIES,
        deadline,
    };
    let bytes = match footprint::allocated_bytes(&staged, bounds) {
        Footprint::Complete(n) | Footprint::Partial(n) => n,
        Footprint::Unavailable => 0,
    };
    if std::fs::remove_dir_all(&staged).is_err() {
        let left = match footprint::allocated_bytes(&staged, bounds) {
            Footprint::Complete(n) | Footprint::Partial(n) => n,
            Footprint::Unavailable => 0,
        };
        return Removal::Failed {
            code: "PURGE_FAILED",
            reclaimed: bytes.saturating_sub(left),
        };
    }
    match place(node) {
        Place::Gone => Removal::Removed(bytes),
        _ => Removal::Failed {
            code: "REMOVAL_UNVERIFIED",
            reclaimed: bytes,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn node(path: &Path) -> Node {
        let m = std::fs::symlink_metadata(path).unwrap();
        Node {
            path: path.to_str().unwrap().to_owned(),
            device: m.dev(),
            inode: m.ino(),
        }
    }

    #[test]
    fn a_replaced_directory_is_never_staged_and_a_staged_one_is_found_again() {
        let base = std::env::temp_dir().join(format!("arc-browser-remove-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("profile/Default")).unwrap();
        let base = std::fs::canonicalize(&base).unwrap();
        let profile = base.join("profile");
        let recorded = node(&profile);
        assert_eq!(place(&recorded), Place::Present);

        // Interrupted after the rename: the staged entry is resumed.
        let staged = staged_path(&recorded).unwrap();
        std::fs::rename(&profile, &staged).unwrap();
        assert_eq!(place(&recorded), Place::Staged);
        std::fs::rename(&staged, &profile).unwrap();

        // Replaced by another directory: changed, and nothing is deleted.
        std::fs::rename(&profile, base.join("moved")).unwrap();
        std::fs::create_dir(&profile).unwrap();
        std::fs::write(profile.join("user-file"), b"keep").unwrap();
        assert_eq!(place(&recorded), Place::Changed);
        let deadline = Instant::now() + Duration::from_secs(60);
        assert_eq!(
            remove(&recorded, deadline),
            Removal::Protected(owned::PROTECTION_PATH_CHANGED)
        );
        assert_eq!(std::fs::read(profile.join("user-file")).unwrap(), b"keep");
        assert!(base.join("moved/Default").is_dir());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
