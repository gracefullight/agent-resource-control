//! Irreversible removal of one leaf through a private slot in the vault.
//!
//! A writer with a directory descriptor can replace an entry between any
//! check and an unlink by name. So the leaf first leaves its source name by
//! an exclusive rename into the vault, and only the moved entry is checked
//! and unlinked. A moved entry that is not the watched inode, or that was
//! written, goes back to its source name only when that name is vacant;
//! otherwise it stays in the slot. Before the move a durable intent names
//! the member-relative path bytes, the expected leaf, its parent and the
//! member; after the move a durable observation names the entry actually
//! in the slot. Restore requires both and re-resolves the parent from the
//! payload, so a leaf retained by an interruption is recoverable at its
//! exact path, and restart recovery never counts it as reclaimed. Unlink
//! and restore both first bind the resolved parent's full path to the
//! recorded trail under the payload; an ancestor that moved away keeps the
//! leaf in the vault. The binding is anchored to the vault's own payload
//! entry (or the recorded original member path), so a payload moved as a
//! whole is refused too.
use super::{
    sys::{
        fstat, is_dir, is_file, link_at, rename_exclusive, same_content, same_entry, stat_at,
        unlink_at, unlink_idle, unmodified, Watch, OWN_MOVE,
    },
    vault::VAULT_ERROR,
    RemoveError,
};
use crate::sweep::start_guard::Permit;
use std::{
    ffi::{CStr, CString},
    io,
    os::fd::RawFd,
};

#[path = "remove_hold_record.rs"]
mod record;

#[cfg(test)]
pub(super) use record::DURING_LOOKUP;
use record::{
    bound, drop_records, write_intent, write_observed, Intent, INTENT, KEEP, OBSERVED, SLOT,
};
pub(super) use record::{restore_retained, Location};

/// Any of these in a vault means a leaf may be retained there. `held` and
/// `held.json` are also the names of earlier deliveries, so a vault they
/// left behind is still recognized as retained data.
pub(super) const NAMES: [&CStr; 4] = [SLOT, KEEP, INTENT, OBSERVED];

/// The private vault and the identity of the payload directory it holds.
#[derive(Clone, Copy)]
pub(super) struct Vault {
    pub(super) fd: RawFd,
    pub(super) member: libc::stat,
}

/// A test-only leaf hook slot.
#[cfg(test)]
pub(super) type Hook = std::cell::RefCell<Option<Box<dyn FnMut()>>>;

#[cfg(test)]
thread_local! {
    /// Test-only: runs after the leaf's final checks and the durable intent,
    /// immediately before the leaf leaves its source name.
    pub(super) static BEFORE_UNLINK: Hook = const { std::cell::RefCell::new(None) };
    /// Test-only: runs right after the move, before the slot is observed.
    pub(super) static AFTER_MOVE: Hook = const { std::cell::RefCell::new(None) };
    /// Test-only: runs once the observed slot identity is durable.
    pub(super) static AFTER_OBSERVED: Hook = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn hook(slot: &'static std::thread::LocalKey<Hook>) {
    slot.with(|hook| {
        if let Some(hook) = hook.borrow_mut().as_mut() {
            hook();
        }
    });
}

thread_local! {
    /// The start permit of a purge until its first irreversible unlink.
    static START: std::cell::RefCell<Option<Permit>> = const { std::cell::RefCell::new(None) };
}

/// Holds the purge's start permit on this thread until the first
/// irreversible unlink (or until dropped).
pub(super) struct Started(());

impl Started {
    pub(super) fn hold(permit: Permit) -> Self {
        START.with(|start| *start.borrow_mut() = Some(permit));
        Self(())
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        unlinked();
    }
}

/// One entry is gone for good: the purge has started, so a later switch
/// commit no longer waits for it.
fn unlinked() {
    drop(START.with(|start| start.borrow_mut().take()));
}

fn guard_error(error: io::Error) -> RemoveError {
    if error.raw_os_error() == Some(libc::EBUSY) {
        RemoveError::Failed("STAGED_IN_USE")
    } else {
        RemoveError::Failed("GUARDED_UNLINK_FAILED")
    }
}

fn kept() -> RemoveError {
    RemoveError::Failed(VAULT_ERROR)
}

/// Remove the leaf or emptied directory `parent/name`, whose purge-time
/// status is `current`.
/// `trail` is the member-relative path of `parent`; `vault` is private and
/// on the same volume.
///
/// A regular file is removed only if no write, truncate, timestamp or mode
/// change reaches it after its final validation. `AT_NODELETEBUSY` sees
/// only descriptors open at the unlink, so a watch registered before that
/// validation reports a writer that closed its descriptor in between, and
/// the `KEEP` name holds the bytes across the first guarded unlink. After
/// that unlink no descriptor was open, so only an open through the private
/// vault can reach the bytes before the second guarded unlink.
pub(super) fn remove_leaf(
    parent: RawFd,
    name: &CStr,
    current: &libc::stat,
    vault: Vault,
    trail: &[CString],
) -> Result<(), RemoveError> {
    let watch = if is_file(current) {
        Some(Observed::open(parent, name, current)?)
    } else {
        None
    };
    let parent_stat = fstat(parent).map_err(|_| RemoveError::Changed)?;
    let intent = Intent::new(trail, name, current, &parent_stat, &vault.member);
    if let Err(error) = write_intent(vault.fd, &intent) {
        // An existing record is retained state and is never dropped here.
        if error.kind() == io::ErrorKind::AlreadyExists {
            return Err(kept());
        }
        drop_records(vault.fd).map_err(|_| kept())?;
        return Err(RemoveError::Failed("HOLD_FAILED"));
    }
    #[cfg(test)]
    hook(&BEFORE_UNLINK);
    // Without a watch, the status change time is the evidence: it is still
    // the validated one immediately before the move.
    if matches!(watch, Some(Observed::Unwritable))
        && !stat_at(parent, name).is_ok_and(|now| unmodified(&now, current))
    {
        drop_records(vault.fd).map_err(|_| kept())?;
        return Err(RemoveError::Changed);
    }
    if let Err(error) = rename_exclusive(parent, name, vault.fd, SLOT) {
        drop_records(vault.fd).map_err(|_| kept())?;
        return Err(if error.kind() == io::ErrorKind::NotFound {
            RemoveError::Changed
        } else {
            RemoveError::Failed("HOLD_FAILED")
        });
    }
    #[cfg(test)]
    hook(&AFTER_MOVE);
    // Whatever held the name is now in the slot. Observe that entry itself
    // and make the observation durable before any unlink or restore.
    let Ok(moved) = stat_at(vault.fd, SLOT) else {
        return Err(kept());
    };
    if write_observed(vault.fd, &intent, &moved).is_err() {
        return Err(kept());
    }
    #[cfg(test)]
    hook(&AFTER_OBSERVED);
    let same =
        same_entry(&moved, current) && watch.as_ref().is_none_or(|watch| watch.follows(&moved));
    // The rename itself is ARC's own event; every other change still counts.
    let unwritten = watch
        .as_ref()
        .is_none_or(|watch| watch.unwritten(OWN_MOVE, current, &moved, vault.fd, SLOT));
    if !same || !unwritten {
        return Err(restore(vault, RemoveError::Changed));
    }
    // The last check before the first unlink: the leaf left a parent that
    // the recorded trail under the bound payload still names. Otherwise its
    // parent moved away and the leaf stays in the slot; nothing is unlinked
    // or restored through the escaped descriptor.
    if !bound(vault.fd, &vault.member, &intent, parent)
        || !stat_at(vault.fd, SLOT).is_ok_and(|now| same_entry(&now, &moved))
    {
        return Err(kept());
    }
    let watch = match watch {
        Some(watch @ Observed::Watch(_)) => watch,
        Some(Observed::Unwritable) => {
            // No event watch: the moved entry's status, change time included,
            // must be exactly as observed after the move, immediately before
            // the guarded unlink. Any write, truncate, timestamp, mode or
            // link change since then moves its change time.
            if !Observed::Unwritable.unwritten(0, current, &moved, vault.fd, SLOT) {
                return Err(restore(vault, RemoveError::Changed));
            }
            if let Err(error) = unlink_idle(vault.fd, SLOT) {
                return Err(restore(vault, guard_error(error)));
            }
            unlinked();
            return drop_records(vault.fd).map_err(|_| kept());
        }
        None => {
            // A symlink, FIFO or socket holds no writable payload, and only
            // an empty directory can be removed.
            let removed = if is_dir(current) {
                unlink_at(vault.fd, SLOT, true).map_err(|_| RemoveError::Failed("UNLINK_FAILED"))
            } else {
                unlink_idle(vault.fd, SLOT).map_err(guard_error)
            };
            if let Err(error) = removed {
                return Err(restore(vault, error));
            }
            unlinked();
            return drop_records(vault.fd).map_err(|_| kept());
        }
    };
    if link_at(vault.fd, SLOT, vault.fd, KEEP).is_err() {
        return Err(restore(vault, RemoveError::Failed("HOLD_FAILED")));
    }
    if let Err(error) = unlink_idle(vault.fd, SLOT) {
        return Err(restore(vault, guard_error(error)));
    }
    if !watch.unwritten(0, current, &moved, vault.fd, KEEP) {
        return Err(restore(vault, RemoveError::Changed));
    }
    // The final path validation, while `KEEP` still retains the bytes: the
    // recorded trail under the vault's payload entry must still bind the
    // parent.
    if !bound(vault.fd, &vault.member, &intent, parent) {
        return Err(kept());
    }
    // A write through a surviving hard link can land and close during that
    // lookup, so drain the queued events and recheck the content after it,
    // immediately before the guarded unlink of the retention link.
    if !watch.unwritten(0, current, &moved, vault.fd, KEEP) {
        return Err(restore(vault, RemoveError::Changed));
    }
    if let Err(error) = unlink_idle(vault.fd, KEEP) {
        return Err(restore(vault, guard_error(error)));
    }
    unlinked();
    drop_records(vault.fd).map_err(|_| kept())
}

/// How a regular file is observed from its final validation to its unlink.
enum Observed {
    /// An event watch on the file itself.
    Watch(Watch),
    /// A single-link file without any write bit that this daemon may not open
    /// even for events; its content is never read (SWP-027). Its status
    /// change time stands in for the watch: it equals the validated one
    /// (itself checked against the captured tree) up to the move, and the
    /// moved entry's own one up to the guarded unlink, which also refuses an
    /// open descriptor. A file with other links, whose change time earlier
    /// unlinks may move, is kept.
    Unwritable,
}

fn unwritable(stat: &libc::stat) -> bool {
    stat.st_mode & 0o222 == 0
}

impl Observed {
    fn open(parent: RawFd, name: &CStr, current: &libc::stat) -> Result<Self, RemoveError> {
        match Watch::open(parent, name) {
            Ok(watch) => {
                if !watch.stat().is_ok_and(|now| unmodified(&now, current)) || watch.changed() {
                    return Err(RemoveError::Changed);
                }
                Ok(Self::Watch(watch))
            }
            Err(error)
                if error.kind() == io::ErrorKind::PermissionDenied
                    && unwritable(current)
                    && current.st_nlink == 1
                    && stat_at(parent, name).is_ok_and(|now| unmodified(&now, current)) =>
            {
                Ok(Self::Unwritable)
            }
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                Err(RemoveError::Failed("GUARDED_UNLINK_FAILED"))
            }
            Err(_) => Err(RemoveError::Changed),
        }
    }

    /// The watch follows the entry observed at the slot.
    fn follows(&self, moved: &libc::stat) -> bool {
        match self {
            Self::Watch(watch) => watch.stat().is_ok_and(|now| same_entry(&now, moved)),
            Self::Unwritable => true,
        }
    }

    /// No change other than `own` reached the file, which `dir`/`name` now
    /// names, and its content is as validated. Without a watch, its whole
    /// status, change time included, is still `moved` (read after the move).
    fn unwritten(
        &self,
        own: u32,
        current: &libc::stat,
        moved: &libc::stat,
        dir: RawFd,
        name: &CStr,
    ) -> bool {
        match self {
            Self::Watch(watch) => {
                !watch.changed_except(own)
                    && watch.stat().is_ok_and(|now| same_content(&now, current))
            }
            Self::Unwritable => stat_at(dir, name).is_ok_and(|now| {
                unmodified(&now, moved) && same_content(&now, current) && unwritable(&now)
            }),
        }
    }
}

/// Return the held entry through the validated production restore into the
/// payload still staged under the vault's payload entry. Any failure keeps
/// it in the vault.
fn restore(vault: Vault, error: RemoveError) -> RemoveError {
    match restore_retained(vault.fd, Location::Staged) {
        Ok(()) => error,
        Err(_) => kept(),
    }
}
