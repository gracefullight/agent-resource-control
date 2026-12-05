//! Bounded, descriptor-relative metadata snapshots for a revalidated tree.
use super::{
    hold::{remove_leaf, Vault},
    sys::{
        blocks, fstat, is_dir, mtime_ms, names, open_at, same_content, same_entry, stat_at,
        unlink_at, unmodified, BoundDir,
    },
    RemoveError,
};
use arc_ipc::sweep::project::{
    PROTECTION_OTHER_FILESYSTEM, PROTECTION_PATH_CHANGED, PROTECTION_PROJECT_DATA,
    PROTECTION_SCAN_INCOMPLETE,
};
use std::{
    collections::HashSet,
    ffi::{CStr, CString},
    os::fd::{AsRawFd, RawFd},
    time::Instant,
};

pub(crate) type FileId = HashSet<(libc::dev_t, u64)>;

/// The entry bound of one walk and the newest `mtime` it read. The
/// inactivity decision uses this newest value, so the approved tree and the
/// verification baseline come from the same descriptor-relative read.
pub(super) struct Budget {
    remaining: u64,
    pub(super) newest: u64,
    deadline: Instant,
}

impl Budget {
    pub(super) fn new(deadline: Instant) -> Self {
        Self {
            remaining: crate::sweep::project::scan::MAX_ENTRIES,
            newest: 0,
            deadline,
        }
    }

    fn read(&mut self, stat: &libc::stat, device: libc::dev_t) -> Result<(), &'static str> {
        if self.remaining == 0 || Instant::now() >= self.deadline {
            return Err(PROTECTION_SCAN_INCOMPLETE);
        }
        self.remaining -= 1;
        if stat.st_dev != device {
            return Err(PROTECTION_OTHER_FILESYSTEM);
        }
        self.newest = self.newest.max(mtime_ms(stat));
        Ok(())
    }
}

pub(super) struct Tree {
    pub(super) stat: libc::stat,
    children: Vec<(CString, Tree)>,
}

impl Tree {
    pub(super) fn capture(
        dir: &BoundDir,
        ids: &mut FileId,
        budget: &mut Budget,
    ) -> Result<Self, &'static str> {
        budget.read(&dir.identity, dir.identity.st_dev)?;
        Self::read(dir.raw(), dir.identity, 0, ids, budget)
    }

    fn read(
        fd: RawFd,
        stat: libc::stat,
        depth: usize,
        ids: &mut FileId,
        budget: &mut Budget,
    ) -> Result<Self, &'static str> {
        if depth > crate::sweep::project::scan::MAX_DEPTH {
            return Err(PROTECTION_SCAN_INCOMPLETE);
        }
        ids.insert((stat.st_dev, stat.st_ino));
        let children = names(fd, budget.remaining)
            .map_err(|_| PROTECTION_SCAN_INCOMPLETE)?
            .into_iter()
            .map(|name| {
                if crate::sweep::project::catalogue::protected_name(name.to_bytes()) {
                    return Err(PROTECTION_PROJECT_DATA);
                }
                let entry = stat_at(fd, &name).map_err(|_| PROTECTION_PATH_CHANGED)?;
                budget.read(&entry, stat.st_dev)?;
                let tree = if is_dir(&entry) {
                    let child = open_at(fd, &name).map_err(|_| PROTECTION_PATH_CHANGED)?;
                    if !fstat(child.as_raw_fd()).is_ok_and(|now| unmodified(&now, &entry)) {
                        return Err(PROTECTION_PATH_CHANGED);
                    }
                    Self::read(child.as_raw_fd(), entry, depth + 1, ids, budget)?
                } else {
                    ids.insert((entry.st_dev, entry.st_ino));
                    Self {
                        stat: entry,
                        children: Vec::new(),
                    }
                };
                Ok((name, tree))
            })
            .collect::<Result<_, _>>()?;
        if !fstat(fd).is_ok_and(|now| unmodified(&now, &stat)) {
            return Err(PROTECTION_PATH_CHANGED);
        }
        Ok(Self { stat, children })
    }

    pub(super) fn verify(&self, fd: RawFd, detached: bool) -> Result<(), RemoveError> {
        let now = fstat(fd).map_err(|_| RemoveError::Changed)?;
        // The rename may update only the top directory's ctime.
        let same = if detached { same_content } else { unmodified };
        if !same(&now, &self.stat) {
            return Err(RemoveError::Changed);
        }
        let current = names(fd, self.children.len() as u64).map_err(|_| RemoveError::Changed)?;
        if current
            .iter()
            .ne(self.children.iter().map(|(name, _)| name))
        {
            return Err(RemoveError::Changed);
        }
        for (name, tree) in &self.children {
            if !stat_at(fd, name).is_ok_and(|now| unmodified(&now, &tree.stat)) {
                return Err(RemoveError::Changed);
            }
            if is_dir(&tree.stat) {
                let child = open_at(fd, name).map_err(|_| RemoveError::Changed)?;
                tree.verify(child.as_raw_fd(), false)?;
            }
        }
        Ok(())
    }

    /// `hold` is the private vault on the payload's volume with the
    /// payload's identity, and `trail` the member-relative path of `parent`. Only the detached top
    /// directory (the payload itself) adds no component.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn purge(
        &self,
        parent: RawFd,
        name: &CStr,
        detached: bool,
        hold: Vault,
        trail: &mut Vec<CString>,
        freed: &mut u64,
        deadline: Instant,
    ) -> Result<(), RemoveError> {
        if Instant::now() >= deadline {
            return Err(RemoveError::Failed("REMOVAL_DEADLINE"));
        }
        let current = stat_at(parent, name).map_err(|_| RemoveError::Changed)?;
        let directory = is_dir(&current);
        // Earlier unlinks of verified hard links can change ctime.
        let matches = if detached || (!directory && self.stat.st_nlink > 1) {
            same_content(&current, &self.stat) && current.st_nlink <= self.stat.st_nlink
        } else {
            unmodified(&current, &self.stat)
        };
        if !matches {
            return Err(RemoveError::Changed);
        }
        if directory {
            let child = open_at(parent, name).map_err(|_| RemoveError::Changed)?;
            if !fstat(child.as_raw_fd()).is_ok_and(|now| unmodified(&now, &current)) {
                return Err(RemoveError::Changed);
            }
            if !detached {
                trail.push(name.to_owned());
            }
            for (name, entry) in &self.children {
                entry.purge(child.as_raw_fd(), name, false, hold, trail, freed, deadline)?;
            }
            if !detached {
                trail.pop();
            }
            if !stat_at(parent, name).is_ok_and(|now| same_entry(&now, &current)) {
                return Err(RemoveError::Changed);
            }
            if detached {
                // The payload's parent is the private vault itself.
                unlink_at(parent, name, true).map_err(|_| RemoveError::Failed("UNLINK_FAILED"))?;
            } else {
                remove_leaf(parent, name, &current, hold, trail)?;
            }
        } else {
            remove_leaf(parent, name, &current, hold, trail)?;
        }
        if directory || current.st_nlink <= 1 {
            *freed = freed.saturating_add(blocks(&current));
        }
        Ok(())
    }
}
