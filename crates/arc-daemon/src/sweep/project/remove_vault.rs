//! A private directory on the registered root's volume, in a location that
//! cannot move together with the source tree: every directory shared by the
//! two paths is a mount point or cannot be renamed by this user. Moving any
//! part of the project therefore never carries the payload along, and the
//! purge never follows a held descriptor into a moved project tree. Without
//! such a location nothing is staged and nothing is removed. The manifest is
//! written before the first rename. Recovery reports a retained payload or
//! held leaf, with or without the payload, and leaves it for an exclusive
//! restore to the recorded parent and name.
use super::{
    hold,
    snapshot::Tree,
    sys::{
        absent, create_file, fstat, make_dir_at, names, open_at, open_record, rename_exclusive,
        same_entry, stat_at, sync, unlink_at, unlink_idle, unmodified, BoundDir,
    },
    Node, RemoveError,
};
use std::{
    ffi::{CStr, CString},
    io::{self, Read},
    os::fd::{AsRawFd, OwnedFd},
    path::Path,
    time::Instant,
};

#[path = "remove_vault_paths.rs"]
mod paths;

#[cfg(test)]
pub(super) use paths::{fixed_relative_to, TEST_ANCHOR};
use paths::{private, recovery_anchors, stage_anchors, uid};

pub(super) const VAULT_ERROR: &str = "STAGED_ENTRY_KEPT";
const CREATE_ERROR: RemoveError = RemoveError::Failed("STAGING_FAILED");
const UNAVAILABLE: RemoveError = RemoveError::Failed("STAGING_UNAVAILABLE");
const RECORD: &CStr = c"restore.json";
const RECORD_FORMAT: &str = "arc-project-sweep-restore-v1";
const MAX_RECORD_BYTES: u64 = 16 * 1024;

fn name(root_inode: u64, member: &Node) -> CString {
    CString::new(format!(
        ".arc-sweep-removal-{:x}-{root_inode:x}-{:x}",
        member.device, member.inode
    ))
    .expect("hex has no NUL")
}

/// A vault left by an interruption before the first rename holds nothing or
/// only its manifest. Remove it when it is verifiably ours and keep any
/// other vault, so the unchanged candidate can be removed on a later pass.
fn reconcile(
    anchor: &BoundDir,
    name: &CStr,
    expected: &RestoreRecord,
    opened: Option<&libc::stat>,
) -> Result<(), RemoveError> {
    let kept = || RemoveError::Failed(VAULT_ERROR);
    let vault = open_at(anchor.raw(), name).map_err(|_| kept())?;
    let identity = fstat(vault.as_raw_fd()).map_err(|_| kept())?;
    if !private(&identity, anchor.identity.st_dev)
        || opened.is_some_and(|opened| !same_entry(opened, &identity))
    {
        return Err(kept());
    }
    match names(vault.as_raw_fd(), 1).map_err(|_| kept())?.as_slice() {
        [] => {}
        [only] if only.as_c_str() == RECORD => {
            remove_record(vault.as_raw_fd(), expected).map_err(|_| kept())?;
        }
        _ => return Err(kept()),
    }
    if !stat_at(anchor.raw(), name).is_ok_and(|now| same_entry(&now, &identity)) {
        return Err(kept());
    }
    // Fails with ENOTEMPTY if anything arrived since the listing.
    unlink_at(anchor.raw(), name, true).map_err(|_| kept())?;
    sync(anchor.raw()).map_err(|_| kept())
}

/// The vault's restore record, read only if it is a private, single-link,
/// bounded file owned by this user that did not change during the read.
fn read_record(vault: libc::c_int) -> io::Result<RestoreRecord> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "unverified sweep record");
    let stat = stat_at(vault, RECORD)?;
    if stat.st_mode & libc::S_IFMT != libc::S_IFREG
        || stat.st_mode & 0o077 != 0
        || stat.st_uid != uid()
        || stat.st_nlink != 1
        || stat.st_size < 0
        || stat.st_size as u64 > MAX_RECORD_BYTES
    {
        return Err(invalid());
    }
    let record = open_record(vault, RECORD)?;
    if !unmodified(&fstat(record.as_raw_fd())?, &stat) {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    record.take(MAX_RECORD_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RECORD_BYTES || !unmodified(&stat_at(vault, RECORD)?, &stat) {
        return Err(invalid());
    }
    let parsed: RestoreRecord = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if parsed.format != RECORD_FORMAT {
        return Err(invalid());
    }
    Ok(parsed)
}

fn remove_record(vault: libc::c_int, expected: &RestoreRecord) -> io::Result<()> {
    if read_record(vault)? != *expected {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unverified sweep record",
        ));
    }
    unlink_idle(vault, RECORD)
}

/// The member's original location named by the vault's validated restore
/// record: the only authorized original path for a held-leaf restore.
pub(super) fn original(vault: libc::c_int) -> io::Result<Node> {
    read_record(vault).map(|record| record.original)
}

/// A staged payload, a held leaf or its record, or an unreadable vault must
/// never count as reclaimed. A held leaf stays retained after the payload
/// went back to the member's original path.
pub(super) fn pending(root: &Node, member: &Node) -> io::Result<bool> {
    let name = name(root.inode, member);
    for path in recovery_anchors(Path::new(&root.path)) {
        let anchor = match BoundDir::open(&path) {
            Ok(anchor) => anchor,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if anchor.identity.st_dev as u64 != root.device {
            continue;
        }
        match open_at(anchor.raw(), &name) {
            Ok(vault) => {
                for entry in [c"payload"].into_iter().chain(hold::NAMES) {
                    if !absent(vault.as_raw_fd(), entry)? {
                        return Ok(true);
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

#[derive(serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct RestoreRecord {
    format: String,
    root: Node,
    original: Node,
    parent_device: u64,
    parent_inode: u64,
}

pub(super) struct Staged {
    source: BoundDir,
    source_name: CString,
    anchor: BoundDir,
    directory: OwnedFd,
    name: CString,
    identity: libc::stat,
    record: RestoreRecord,
    detached: bool,
    #[cfg(test)]
    interrupted: bool,
}

impl Staged {
    pub(super) fn create(
        root: &BoundDir,
        source: BoundDir,
        source_name: CString,
        member: &Node,
    ) -> Result<Self, RemoveError> {
        let root_node = Node {
            path: root.path.to_str().ok_or(CREATE_ERROR)?.to_owned(),
            device: root.identity.st_dev as u64,
            inode: root.identity.st_ino,
        };
        if pending(&root_node, member).map_err(|_| CREATE_ERROR)? {
            return Err(RemoveError::Failed(VAULT_ERROR));
        }
        let name = name(root_node.inode, member);
        let record = RestoreRecord {
            format: RECORD_FORMAT.into(),
            root: root_node,
            original: member.clone(),
            parent_device: source.identity.st_dev as u64,
            parent_inode: source.identity.st_ino,
        };
        for entry in stage_anchors(root) {
            let anchor = match entry {
                Ok(anchor) => anchor,
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::NotFound
                            | io::ErrorKind::PermissionDenied
                            | io::ErrorKind::CrossesDevices
                            | io::ErrorKind::ReadOnlyFilesystem
                    ) =>
                {
                    continue;
                }
                Err(_) => return Err(CREATE_ERROR),
            };
            if anchor.identity.st_dev != root.identity.st_dev {
                continue;
            }
            if !absent(anchor.raw(), &name).map_err(|_| CREATE_ERROR)? {
                reconcile(&anchor, &name, &record, None)?;
            }
            match make_dir_at(anchor.raw(), &name) {
                Ok(()) => {
                    let directory = open_at(anchor.raw(), &name).map_err(|_| CREATE_ERROR)?;
                    let identity = fstat(directory.as_raw_fd()).map_err(|_| CREATE_ERROR)?;
                    if !private(&identity, anchor.identity.st_dev) {
                        return Err(CREATE_ERROR);
                    }
                    let item = Self {
                        source,
                        source_name,
                        anchor,
                        directory,
                        name,
                        identity,
                        record,
                        detached: false,
                        #[cfg(test)]
                        interrupted: false,
                    };
                    item.write_record()?;
                    return Ok(item);
                }
                Err(error)
                    if matches!(
                        error.raw_os_error(),
                        Some(libc::EACCES | libc::EPERM | libc::EROFS)
                    ) =>
                {
                    continue
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    return Err(RemoveError::Failed(VAULT_ERROR))
                }
                Err(_) => return Err(CREATE_ERROR),
            }
        }
        Err(UNAVAILABLE)
    }

    fn write_record(&self) -> Result<(), RemoveError> {
        let directory = self.directory.as_raw_fd();
        let mut record = create_file(directory, RECORD).map_err(|_| CREATE_ERROR)?;
        serde_json::to_writer(&mut record, &self.record).map_err(|_| CREATE_ERROR)?;
        // Require this filesystem to reject guarded unlink of an open file
        // before detaching the candidate. This probe can only touch our record.
        if !matches!(unlink_idle(directory, RECORD), Err(error) if error.raw_os_error() == Some(libc::EBUSY))
        {
            return Err(RemoveError::Failed("GUARDED_UNLINK_UNAVAILABLE"));
        }
        record
            .sync_all()
            .and_then(|()| sync(directory))
            .and_then(|()| sync(self.anchor.raw()))
            .map_err(|_| CREATE_ERROR)
    }

    pub(super) fn check_source(&self, tree: &Tree) -> Result<(), RemoveError> {
        self.source.check()?;
        self.check_location()?;
        if stat_at(self.source.raw(), &self.source_name)
            .is_ok_and(|now| unmodified(&now, &tree.stat))
        {
            Ok(())
        } else {
            Err(RemoveError::Changed)
        }
    }

    fn check_location(&self) -> Result<(), RemoveError> {
        self.anchor.check()?;
        if stat_at(self.anchor.raw(), &self.name).is_ok_and(|now| same_entry(&now, &self.identity))
        {
            Ok(())
        } else {
            Err(RemoveError::Changed)
        }
    }

    pub(super) fn detach(&mut self) -> Result<(), RemoveError> {
        rename_exclusive(
            self.source.raw(),
            &self.source_name,
            self.directory.as_raw_fd(),
            c"payload",
        )
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                RemoveError::Changed
            } else {
                RemoveError::Failed("DETACH_FAILED")
            }
        })?;
        self.detached = true;
        Ok(())
    }

    pub(super) fn check_detached(&self) -> Result<(), RemoveError> {
        self.source.check()?;
        self.check_location()?;
        if absent(self.source.raw(), &self.source_name).unwrap_or(false) {
            Ok(())
        } else {
            Err(RemoveError::Changed)
        }
    }

    pub(super) fn verify(&self, tree: &Tree) -> Result<(), RemoveError> {
        self.check_detached()?;
        let payload =
            open_at(self.directory.as_raw_fd(), c"payload").map_err(|_| RemoveError::Changed)?;
        tree.verify(payload.as_raw_fd(), true)
    }

    pub(super) fn sync_detach(&self) -> Result<(), RemoveError> {
        sync(self.source.raw())
            .and_then(|()| sync(self.directory.as_raw_fd()))
            .map_err(|_| CREATE_ERROR)
    }

    pub(super) fn purge(
        &mut self,
        tree: &Tree,
        freed: &mut u64,
        deadline: Instant,
    ) -> Result<(), RemoveError> {
        let directory = self.directory.as_raw_fd();
        let vault = hold::Vault {
            fd: directory,
            member: tree.stat,
        };
        tree.purge(
            directory,
            c"payload",
            true,
            vault,
            &mut Vec::new(),
            freed,
            deadline,
        )?;
        self.detached = false;
        Ok(())
    }

    pub(super) fn restore(&mut self) -> io::Result<()> {
        if self.detached {
            rename_exclusive(
                self.directory.as_raw_fd(),
                c"payload",
                self.source.raw(),
                &self.source_name,
            )?;
            sync(self.source.raw()).and_then(|()| sync(self.directory.as_raw_fd()))?;
            self.detached = false;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn interrupt(mut self) {
        self.interrupted = true;
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        #[cfg(test)]
        if self.interrupted {
            return;
        }
        if !self.detached {
            let _ = reconcile(&self.anchor, &self.name, &self.record, Some(&self.identity));
        }
    }
}
