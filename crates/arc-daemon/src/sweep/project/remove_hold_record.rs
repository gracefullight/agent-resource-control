//! Durable hold records and the validated, exclusive restore of a held leaf.
//!
//! The intent is written before the move and names the member-relative
//! path bytes, the expected entry, its parent and the member. Only the
//! observation, written after the move from a stat of the slot itself,
//! names the entry the slot actually holds. Without a valid observation
//! that matches the intent and the slot, nothing is restored and nothing
//! is inferred from the expected inode.
use super::super::{
    sys::{
        create_file, fd_path, fstat, is_dir, open_at, open_record, rename_exclusive, same_entry,
        stat_at, sync, unlink_at, unmodified, BoundDir,
    },
    vault,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    ffi::{CStr, CString},
    io::{self, Read},
    os::{
        fd::{AsRawFd, OwnedFd, RawFd},
        unix::ffi::OsStrExt,
    },
    path::Path,
};

pub(super) const SLOT: &CStr = c"held";
pub(super) const KEEP: &CStr = c"held.keep";
pub(super) const INTENT: &CStr = c"held.json";
pub(super) const OBSERVED: &CStr = c"held.observed.json";
pub(super) const PAYLOAD: &CStr = c"payload";
const INTENT_FORMAT: &str = "arc-project-sweep-hold-intent-v2";
const OBSERVED_FORMAT: &str = "arc-project-sweep-hold-observed-v2";
/// 64 levels of 255-byte names, each byte a JSON number.
const MAX_RECORD_BYTES: u64 = 128 * 1024;

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Intent {
    format: String,
    slot: String,
    /// Member-relative path, one byte string per component.
    path: Vec<Vec<u8>>,
    expected_device: u64,
    expected_inode: u64,
    expected_type: u32,
    parent_device: u64,
    parent_inode: u64,
    member_device: u64,
    member_inode: u64,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
struct Observed {
    format: String,
    intent: Intent,
    device: u64,
    inode: u64,
    file_type: u32,
}

fn kind(stat: &libc::stat) -> u32 {
    u32::from(stat.st_mode & libc::S_IFMT)
}

fn identifies(stat: &libc::stat, device: u64, inode: u64) -> bool {
    stat.st_dev as u64 == device && stat.st_ino == inode
}

impl Intent {
    pub(super) fn new(
        trail: &[CString],
        name: &CStr,
        expected: &libc::stat,
        parent: &libc::stat,
        member: &libc::stat,
    ) -> Self {
        Self {
            format: INTENT_FORMAT.into(),
            slot: "held".into(),
            path: trail
                .iter()
                .map(|part| part.to_bytes().to_vec())
                .chain([name.to_bytes().to_vec()])
                .collect(),
            expected_device: expected.st_dev as u64,
            expected_inode: expected.st_ino,
            expected_type: kind(expected),
            parent_device: parent.st_dev as u64,
            parent_inode: parent.st_ino,
            member_device: member.st_dev as u64,
            member_inode: member.st_ino,
        }
    }

    fn valid(&self) -> bool {
        self.format == INTENT_FORMAT
            && self.slot == "held"
            && !self.path.is_empty()
            && self.path.iter().all(|part| {
                !part.is_empty()
                    && part != b"."
                    && part != b".."
                    && !part.iter().any(|byte| matches!(byte, b'/' | 0))
            })
    }

    fn parents(&self) -> &[Vec<u8>] {
        &self.path[..self.path.len() - 1]
    }
}

#[cfg(test)]
thread_local! {
    /// Test-only: runs after each component of a hold lookup is opened.
    pub(in super::super) static DURING_LOOKUP: super::Hook = const { std::cell::RefCell::new(None) };
}

/// Where the member directory of a restore is authorized to be.
pub(in super::super) enum Location {
    /// The payload entry of the verified vault.
    Staged,
    /// The member's original path from the vault's validated restore record.
    #[cfg_attr(not(test), allow(dead_code))]
    Original,
}

/// The authorized directory entry that names the member, independent of
/// any descriptor being walked: a directory, the entry's name in it, and
/// the full path both had when the binding started.
struct Anchor {
    _bound: Option<BoundDir>,
    dir: RawFd,
    dir_path: Vec<u8>,
    name: CString,
}

impl Anchor {
    /// The verified vault's `payload` entry.
    fn staged(vault: RawFd) -> io::Result<Self> {
        Ok(Self {
            _bound: None,
            dir: vault,
            dir_path: fd_path(vault)?,
            name: PAYLOAD.into(),
        })
    }

    /// The original member path recorded in the vault, opened component
    /// by component without following a link.
    fn original(vault: RawFd, intent: &Intent) -> io::Result<Self> {
        let node = vault::original(vault)?;
        if node.device != intent.member_device || node.inode != intent.member_inode {
            return Err(invalid());
        }
        let path = Path::new(&node.path);
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(invalid());
        };
        let bound = BoundDir::open(parent)?;
        Ok(Self {
            dir: bound.raw(),
            dir_path: parent.as_os_str().as_bytes().to_vec(),
            name: CString::new(name.as_bytes())?,
            _bound: Some(bound),
        })
    }

    fn path(&self) -> Vec<u8> {
        let mut path = self.dir_path.clone();
        path.push(b'/');
        path.extend_from_slice(self.name.to_bytes());
        path
    }

    /// Open the member through its authorized name, never through a link.
    fn open(&self, intent: &Intent) -> io::Result<OwnedFd> {
        let member = open_at(self.dir, &self.name)?;
        let at = fstat(member.as_raw_fd())?;
        if !is_dir(&at) || !identifies(&at, intent.member_device, intent.member_inode) {
            return Err(invalid());
        }
        Ok(member)
    }

    /// Whether the directory is still at its path and the authorized name
    /// still identifies the opened member `at`.
    fn names(&self, at: &libc::stat) -> bool {
        fd_path(self.dir).is_ok_and(|now| now == self.dir_path)
            && stat_at(self.dir, &self.name).is_ok_and(|now| same_entry(&now, at))
    }
}

/// Open the directory at `trail` under `member` without following a link.
/// Each component is opened through the previous descriptor, so an
/// ancestor moved after its open still leads to its own children; only
/// [`bind`] decides whether the result is still under `member`.
fn resolve(member: RawFd, trail: &[Vec<u8>]) -> io::Result<OwnedFd> {
    let mut fd = open_at(member, c".")?;
    for part in trail {
        fd = open_at(fd.as_raw_fd(), &CString::new(part.as_slice())?)?;
        #[cfg(test)]
        super::hook(&DURING_LOOKUP);
    }
    Ok(fd)
}

/// The recorded parent of the held leaf under `member`, opened through
/// `anchor`, or `None`. After the lookup, immediately before the caller's
/// effect, the authorized name must still identify the opened member, the
/// resolved directory must be the recorded parent, and its full path must
/// be the authorized member path joined with the recorded trail. A member
/// or ancestor moved during or after the lookup, an unreadable path or
/// another identity yields `None`.
fn bind(anchor: &Anchor, member: RawFd, intent: &Intent) -> Option<OwnedFd> {
    let resolved = resolve(member, intent.parents()).ok()?;
    let at = fstat(member).ok()?;
    let stat = fstat(resolved.as_raw_fd()).ok()?;
    if !identifies(&at, intent.member_device, intent.member_inode)
        || !is_dir(&stat)
        || !identifies(&stat, intent.parent_device, intent.parent_inode)
        || !anchor.names(&at)
    {
        return None;
    }
    let authorized = anchor.path();
    let mut expected = authorized.clone();
    for part in intent.parents() {
        expected.push(b'/');
        expected.extend_from_slice(part);
    }
    (fd_path(member).ok()? == authorized && fd_path(resolved.as_raw_fd()).ok()? == expected)
        .then_some(resolved)
}

/// Whether `trail` under the verified vault's payload entry still binds the
/// recorded parent, which the traversal descriptor `parent` also names.
pub(super) fn bound(vault: RawFd, member: &libc::stat, intent: &Intent, parent: RawFd) -> bool {
    let Ok(anchor) = Anchor::staged(vault) else {
        return false;
    };
    let Ok(payload) = anchor.open(intent) else {
        return false;
    };
    fstat(payload.as_raw_fd()).is_ok_and(|now| same_entry(&now, member))
        && bind(&anchor, payload.as_raw_fd(), intent).is_some()
        && fstat(parent)
            .is_ok_and(|now| identifies(&now, intent.parent_device, intent.parent_inode))
}

fn write_json(vault: RawFd, name: &CStr, value: &impl Serialize) -> io::Result<()> {
    // An existing record is retained state; never replace it.
    let mut file = create_file(vault, name)?;
    serde_json::to_writer(&mut file, value).map_err(io::Error::from)?;
    file.sync_all()?;
    sync(vault)
}

/// Durably record the intent before the move.
pub(super) fn write_intent(vault: RawFd, intent: &Intent) -> io::Result<()> {
    write_json(vault, INTENT, intent)
}

/// Durably associate the entry actually in the slot with the intent.
pub(super) fn write_observed(vault: RawFd, intent: &Intent, moved: &libc::stat) -> io::Result<()> {
    let observed = Observed {
        format: OBSERVED_FORMAT.into(),
        intent: intent.clone(),
        device: moved.st_dev as u64,
        inode: moved.st_ino,
        file_type: kind(moved),
    };
    write_json(vault, OBSERVED, &observed)
}

fn absent(vault: RawFd, name: &CStr) -> io::Result<bool> {
    match stat_at(vault, name) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

/// Drop the observation, then the intent.
pub(super) fn drop_records(vault: RawFd) -> io::Result<()> {
    for name in [OBSERVED, INTENT] {
        if !absent(vault, name)? {
            unlink_at(vault, name, false)?;
        }
    }
    sync(vault)
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unverified hold record")
}

fn read_record<T: DeserializeOwned>(vault: RawFd, name: &CStr) -> io::Result<T> {
    let stat = stat_at(vault, name)?;
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    if stat.st_mode & libc::S_IFMT != libc::S_IFREG
        || stat.st_mode & 0o077 != 0
        || stat.st_uid != uid
        || stat.st_nlink != 1
        || stat.st_size < 0
        || stat.st_size as u64 > MAX_RECORD_BYTES
    {
        return Err(invalid());
    }
    let record = open_record(vault, name)?;
    if !unmodified(&fstat(record.as_raw_fd())?, &stat) {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    record.take(MAX_RECORD_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RECORD_BYTES || !unmodified(&stat_at(vault, name)?, &stat) {
        return Err(invalid());
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

fn optional(vault: RawFd, name: &CStr) -> io::Result<Option<libc::stat>> {
    match stat_at(vault, name) {
        Ok(stat) => Ok(Some(stat)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Put the held entry back at its recorded path under the member directory
/// at `location` (the staged payload or the member at its recorded original
/// path), only if that name is vacant, then drop its other private name and
/// the records. Every check precedes the exclusive rename; any failure
/// leaves the entry and both records in the vault. A missing, partial,
/// legacy or conflicting record restores nothing.
pub(in super::super) fn restore_retained(vault: RawFd, location: Location) -> io::Result<()> {
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    let identity = fstat(vault)?;
    if !is_dir(&identity) || identity.st_uid != uid || identity.st_mode & 0o077 != 0 {
        return Err(invalid());
    }
    let intent: Intent = read_record(vault, INTENT)?;
    let observed: Observed = read_record(vault, OBSERVED)?;
    if !intent.valid()
        || observed.format != OBSERVED_FORMAT
        || observed.intent != intent
        || observed.device != identity.st_dev as u64
    {
        return Err(invalid());
    }
    let (from, entry) = match (optional(vault, SLOT)?, optional(vault, KEEP)?) {
        (Some(slot), Some(keep)) if same_entry(&slot, &keep) => (SLOT, slot),
        (Some(slot), None) => (SLOT, slot),
        (None, Some(keep)) => (KEEP, keep),
        _ => return Err(invalid()),
    };
    if !identifies(&entry, observed.device, observed.inode) || kind(&entry) != observed.file_type {
        return Err(invalid());
    }
    let anchor = match location {
        Location::Staged => Anchor::staged(vault)?,
        Location::Original => Anchor::original(vault, &intent)?,
    };
    let member = anchor.open(&intent)?;
    // The full-path binding is the last check before the exclusive rename,
    // so nothing is restored into a member or ancestor that moved away.
    let Some(parent) = bind(&anchor, member.as_raw_fd(), &intent) else {
        return Err(invalid());
    };
    let name = CString::new(intent.path[intent.path.len() - 1].as_slice())?;
    rename_exclusive(vault, from, parent.as_raw_fd(), &name)?;
    sync(parent.as_raw_fd())?;
    sync(vault)?;
    if !stat_at(parent.as_raw_fd(), &name).is_ok_and(|now| same_entry(&now, &entry)) {
        return Err(invalid());
    }
    let other = if from == SLOT { KEEP } else { SLOT };
    if let Some(now) = optional(vault, other)? {
        if !same_entry(&now, &entry) {
            return Err(invalid());
        }
        unlink_at(vault, other, false)?;
    }
    drop_records(vault)
}
