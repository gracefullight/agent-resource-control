//! Stage complete members outside the registered root before purging. An
//! interruption or failed restore leaves a private, identifiable copy for
//! recovery. Restart reconciliation never purges that copy.
use super::identity::{GroupIdentity, Node};
use crate::sweep::start_guard::{self, Point};
use std::{ffi::CString, io, os::unix::ffi::OsStrExt, path::Path, time::Instant};

#[path = "remove_activity.rs"]
pub(crate) mod activity;
#[path = "remove_hold.rs"]
mod hold;
#[path = "remove_snapshot.rs"]
pub(crate) mod snapshot;
#[path = "remove_sys.rs"]
mod sys;
#[path = "remove_vault.rs"]
mod vault;

use super::inactivity::TreeFacts;
use arc_ipc::sweep::project::PROTECTION_PATH_CHANGED as CHANGED;
use snapshot::{FileId, Tree};
use sys::BoundDir;
use vault::{Staged, VAULT_ERROR};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Removal {
    Removed(u64),
    Changed(u64),
    Blocked,
    Failed { code: &'static str, reclaimed: u64 },
}

enum RemoveError {
    Changed,
    Blocked,
    Failed(&'static str),
}

impl RemoveError {
    fn outcome(self, reclaimed: u64) -> Removal {
        match self {
            Self::Changed => Removal::Changed(reclaimed),
            Self::Blocked => Removal::Blocked,
            Self::Failed(code) => Removal::Failed { code, reclaimed },
        }
    }
}

struct Member {
    node: Node,
    tree: Tree,
}

/// Metadata for the whole group, captured before the writer marks it DELETING.
pub(crate) struct Prepared {
    root: BoundDir,
    members: Vec<Member>,
    ids: FileId,
    newest_mtime_ms: u64,
    deadline: Instant,
}

impl Prepared {
    /// One bounded walk of every member: the inactivity evidence and the
    /// baseline every later read must match.
    pub(crate) fn capture(
        identity: GroupIdentity,
        deadline: Instant,
    ) -> Result<Self, &'static str> {
        let root = BoundDir::open(Path::new(&identity.root.path)).map_err(|_| CHANGED)?;
        if !root.matches(&identity.root) {
            return Err(CHANGED);
        }
        let mut ids = FileId::default();
        let mut budget = snapshot::Budget::new(deadline);
        let members = identity
            .members
            .into_iter()
            .map(|node| {
                let path = Path::new(&node.path);
                if path
                    .components()
                    .any(|part| super::catalogue::staging_name(part.as_os_str().as_bytes()))
                {
                    return Err(arc_ipc::sweep::project::PROTECTION_PROJECT_DATA);
                }
                if node.device != identity.root.device {
                    return Err(arc_ipc::sweep::project::PROTECTION_OTHER_FILESYSTEM);
                }
                if path == root.path || !path.starts_with(&root.path) {
                    return Err(CHANGED);
                }
                let dir = BoundDir::open(path).map_err(|_| CHANGED)?;
                if !dir.matches(&node) {
                    return Err(CHANGED);
                }
                let tree = Tree::capture(&dir, &mut ids, &mut budget)?;
                Ok(Member { node, tree })
            })
            .collect::<Result<_, &'static str>>()?;
        Ok(Self {
            root,
            members,
            ids,
            newest_mtime_ms: budget.newest,
            deadline,
        })
    }

    /// The facts of the captured walk; a capture is complete or an error.
    pub(crate) fn tree_facts(&self) -> TreeFacts {
        TreeFacts {
            newest_mtime_ms: self.newest_mtime_ms,
            complete: true,
            protection: None,
        }
    }
}

/// Observation points. Production waits only at the start barrier
/// (`before_start`).
pub(super) struct Hooks<'a> {
    /// Before the first member leaves its source name.
    pub(super) barrier: &'a mut dyn FnMut() -> io::Result<()>,
    pub(super) before_detach: &'a mut dyn FnMut() -> io::Result<()>,
    pub(super) before_purge: &'a mut dyn FnMut() -> io::Result<()>,
    /// After the first process listing of the activity check.
    pub(super) after_listing: &'a mut dyn FnMut(),
    /// After the last location check, immediately before the purge.
    pub(super) after_checks: &'a mut dyn FnMut() -> io::Result<()>,
    /// After the staged tree is verified and found idle, before the start
    /// permit of the first irreversible unlink is taken.
    pub(super) before_start: &'a mut dyn FnMut() -> io::Result<()>,
}

pub(crate) fn remove(prepared: Prepared) -> Removal {
    remove_with(
        prepared,
        Hooks {
            barrier: &mut || Ok(()),
            before_detach: &mut || Ok(()),
            before_purge: &mut || Ok(()),
            after_listing: &mut || {},
            after_checks: &mut || Ok(()),
            before_start: &mut || start_guard::wait_blocking(Point::Project),
        },
    )
}

pub(crate) fn pending(root: &Node, member: &Node) -> io::Result<bool> {
    vault::pending(root, member)
}

fn remove_with(prepared: Prepared, hooks: Hooks<'_>) -> Removal {
    let Hooks {
        barrier,
        before_detach,
        before_purge,
        after_listing,
        after_checks,
        before_start,
    } = hooks;
    let mut items = Vec::with_capacity(prepared.members.len());
    let mut reclaimed = 0;
    let result = (|| {
        let mut start = Start {
            barrier,
            started: false,
        };
        for member in &prepared.members {
            if Instant::now() >= prepared.deadline {
                return Err(RemoveError::Failed("REMOVAL_DEADLINE"));
            }
            let item = isolate(&prepared.root, member, &mut start, before_detach)?;
            let synced = item.sync_detach();
            items.push(item);
            synced?;
        }
        if items.is_empty() {
            return Ok(());
        }
        for (item, member) in items.iter().zip(&prepared.members) {
            item.verify(&member.tree)?;
        }
        before_purge().map_err(|_| RemoveError::Failed("PURGE_HOOK_FAILED"))?;
        prepared.root.check()?;
        for item in &items {
            item.check_detached()?;
        }
        match activity::unused(&prepared.ids, prepared.deadline, after_listing) {
            Some(true) => {}
            Some(false) => return Err(RemoveError::Failed("STAGED_IN_USE")),
            None => return Err(RemoveError::Failed("STAGED_ACTIVITY_UNVERIFIED")),
        }
        before_start().map_err(|_| RemoveError::Failed("START_BARRIER_FAILED"))?;
        // Re-resolve the source namespace after the final observation. A
        // move or replacement leaves the staged tree available for restore.
        prepared.root.check()?;
        for item in &items {
            item.check_detached()?;
        }
        after_checks().map_err(|_| RemoveError::Failed("PURGE_HOOK_FAILED"))?;
        // SAFE-013: the first irreversible unlink is a new destructive start.
        // An OFF committed before it restores the staged members; once that
        // unlink is done, the rest of the purge is already-started work.
        let permit = start_guard::begin().ok_or(RemoveError::Blocked)?;
        let started = hold::Started::hold(permit);
        for (item, member) in items.iter_mut().zip(&prepared.members) {
            item.purge(&member.tree, &mut reclaimed, prepared.deadline)?;
        }
        drop(started);
        Ok(())
    })();

    if let Err(error) = result {
        let mut kept = false;
        for item in items.iter_mut().rev() {
            kept |= item.restore().is_err();
        }
        return if kept {
            RemoveError::Failed(VAULT_ERROR).outcome(reclaimed)
        } else {
            error.outcome(reclaimed)
        };
    }
    Removal::Removed(reclaimed)
}

struct Start<'a> {
    barrier: &'a mut dyn FnMut() -> io::Result<()>,
    started: bool,
}

impl Start<'_> {
    /// The first member's (reversible) rename also follows the committed
    /// switch, so an OFF committed before a pass stages nothing.
    fn detach(&mut self, item: &mut Staged) -> Result<(), RemoveError> {
        if self.started {
            return item.detach();
        }
        let _permit = start_guard::begin().ok_or(RemoveError::Blocked)?;
        item.detach()?;
        self.started = true;
        Ok(())
    }
}

fn isolate(
    root: &BoundDir,
    member: &Member,
    start: &mut Start<'_>,
    before_detach: &mut dyn FnMut() -> io::Result<()>,
) -> Result<Staged, RemoveError> {
    let path = Path::new(&member.node.path);
    let parent = path.parent().ok_or(RemoveError::Changed)?;
    let name = path.file_name().ok_or(RemoveError::Changed)?;
    let name = CString::new(name.as_bytes()).map_err(|_| RemoveError::Changed)?;
    let parent = BoundDir::open(parent).map_err(|_| RemoveError::Changed)?;
    // Stage setup is reversible and no source name has changed yet.
    let mut item = Staged::create(root, parent, name, &member.node)?;
    if !start.started {
        (start.barrier)().map_err(|_| RemoveError::Failed("START_BARRIER_FAILED"))?;
    }
    root.check()?;
    item.check_source(&member.tree)?;
    before_detach().map_err(|_| RemoveError::Failed("DETACH_HOOK_FAILED"))?;
    start.detach(&mut item)?;
    Ok(item)
}

#[cfg(test)]
#[path = "remove_tests.rs"]
mod tests;
