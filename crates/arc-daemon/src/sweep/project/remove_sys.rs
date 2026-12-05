//! Descriptor-relative filesystem calls used by Project removal. None of
//! them follows a symlink.
use super::{super::identity::Node, RemoveError};
use std::{
    ffi::{CStr, CString},
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::ffi::OsStrExt,
    },
    path::{Component, Path, PathBuf},
};

pub(super) struct BoundDir {
    fd: OwnedFd,
    pub(super) path: PathBuf,
    pub(super) identity: libc::stat,
}

impl BoundDir {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        let mut fd = open_at(libc::AT_FDCWD, c"/")?;
        let mut parts = path.components();
        if parts.next() != Some(Component::RootDir) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "absolute path"));
        }
        for part in parts {
            let Component::Normal(part) = part else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "path component",
                ));
            };
            fd = open_at(fd.as_raw_fd(), &CString::new(part.as_bytes())?)?;
        }
        let identity = fstat(fd.as_raw_fd())?;
        let dir = Self {
            fd,
            path: path.to_owned(),
            identity,
        };
        if !dir.at_path() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "directory moved"));
        }
        Ok(dir)
    }

    pub(super) fn raw(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    pub(super) fn matches(&self, node: &Node) -> bool {
        self.identity.st_dev as u64 == node.device && self.identity.st_ino == node.inode
    }

    pub(super) fn check(&self) -> Result<(), RemoveError> {
        if Self::open(&self.path).is_ok_and(|now| same_entry(&now.identity, &self.identity)) {
            Ok(())
        } else {
            Err(RemoveError::Changed)
        }
    }

    fn at_path(&self) -> bool {
        fd_path(self.raw()).is_ok_and(|path| path == self.path.as_os_str().as_bytes())
    }
}

/// The kernel's current full path of the open directory `fd`. It follows
/// every rename of the directory or its ancestors since the open.
#[cfg(target_os = "macos")]
pub(super) fn fd_path(fd: RawFd) -> io::Result<Vec<u8>> {
    let mut bytes = [0_u8; libc::PATH_MAX as usize];
    // SAFETY: F_GETPATH writes at most MAXPATHLEN bytes to this buffer.
    if unsafe { libc::fcntl(fd, libc::F_GETPATH, bytes.as_mut_ptr()) } != 0 {
        return Err(last_error());
    }
    CStr::from_bytes_until_nul(&bytes)
        .map(|path| path.to_bytes().to_vec())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "descriptor path"))
}

#[cfg(not(target_os = "macos"))]
pub(super) fn fd_path(fd: RawFd) -> io::Result<Vec<u8>> {
    std::fs::read_link(format!("/proc/self/fd/{fd}"))
        .map(|path| path.as_os_str().as_bytes().to_vec())
}

fn last_error() -> io::Error {
    io::Error::last_os_error()
}

fn owned(fd: libc::c_int) -> io::Result<OwnedFd> {
    if fd < 0 {
        Err(last_error())
    } else {
        // SAFETY: fd is a newly owned descriptor.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }
}

/// Open the directory `name` under `parent`; a symlink fails the open.
pub(super) fn open_at(parent: RawFd, name: &CStr) -> io::Result<OwnedFd> {
    // SAFETY: name is NUL terminated; parent stays open during openat.
    owned(unsafe {
        libc::openat(
            parent,
            name.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    })
}

pub(super) fn stat_at(parent: RawFd, name: &CStr) -> io::Result<libc::stat> {
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: stat is writable; AT_SYMLINK_NOFOLLOW never follows a link.
    if unsafe {
        libc::fstatat(
            parent,
            name.as_ptr(),
            stat.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(last_error());
    }
    // SAFETY: a successful fstatat initialized the structure.
    Ok(unsafe { stat.assume_init() })
}

pub(super) fn fstat(fd: RawFd) -> io::Result<libc::stat> {
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fd is live and stat is writable.
    if unsafe { libc::fstat(fd, stat.as_mut_ptr()) } != 0 {
        return Err(last_error());
    }
    // SAFETY: a successful fstat initialized the structure.
    Ok(unsafe { stat.assume_init() })
}

pub(super) fn unlink_at(parent: RawFd, name: &CStr, directory: bool) -> io::Result<()> {
    let flags = if directory { libc::AT_REMOVEDIR } else { 0 };
    unlink_with_flags(parent, name, flags)
}

/// Darwin checks for a busy vnode at removal, including a descriptor in
/// transit between processes. Never retry this with an unconditional unlink.
pub(super) fn unlink_idle(parent: RawFd, name: &CStr) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        // <sys/fcntl.h>; the Rust libc crate does not export this flag.
        const AT_NODELETEBUSY: libc::c_int = 0x4000;
        unlink_with_flags(parent, name, AT_NODELETEBUSY)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (parent, name);
        Err(io::ErrorKind::Unsupported.into())
    }
}

fn unlink_with_flags(parent: RawFd, name: &CStr, flags: libc::c_int) -> io::Result<()> {
    // SAFETY: name is NUL terminated; parent stays open.
    if unsafe { libc::unlinkat(parent, name.as_ptr(), flags) } != 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Add the name `to/to_name` for the file `from/from_name`; never follows a
/// symlink and never replaces an existing entry.
pub(super) fn link_at(from: RawFd, from_name: &CStr, to: RawFd, to_name: &CStr) -> io::Result<()> {
    // SAFETY: both names are NUL terminated; both descriptors stay open.
    if unsafe { libc::linkat(from, from_name.as_ptr(), to, to_name.as_ptr(), 0) } != 0 {
        return Err(last_error());
    }
    Ok(())
}

/// A change watch on one file. Its event-only descriptor never counts as a
/// use of the vnode, so it leaves `AT_NODELETEBUSY` decisions unchanged,
/// while every write, truncate, timestamp, mode or rename change after
/// registration is queued for [`Watch::changed`].
pub(super) struct Watch {
    fd: OwnedFd,
    #[cfg(target_os = "macos")]
    queue: OwnedFd,
}

#[cfg(target_os = "macos")]
const WATCHED: u32 = libc::NOTE_WRITE
    | libc::NOTE_EXTEND
    | libc::NOTE_ATTRIB
    | libc::NOTE_RENAME
    | libc::NOTE_REVOKE;

impl Watch {
    #[cfg(target_os = "macos")]
    pub(super) fn open(parent: RawFd, name: &CStr) -> io::Result<Self> {
        // SAFETY: name is NUL terminated; parent stays open. NONBLOCK keeps a
        // substituted FIFO from blocking the open.
        let fd = owned(unsafe {
            libc::openat(
                parent,
                name.as_ptr(),
                libc::O_EVTONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        })?;
        // SAFETY: kqueue takes no arguments and returns a new descriptor.
        let queue = owned(unsafe { libc::kqueue() })?;
        let change = libc::kevent {
            ident: fd.as_raw_fd() as libc::uintptr_t,
            filter: libc::EVFILT_VNODE,
            flags: libc::EV_ADD | libc::EV_CLEAR,
            fflags: WATCHED,
            data: 0,
            udata: std::ptr::null_mut(),
        };
        let now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: one live change record, no output buffer, both fds open.
        if unsafe { libc::kevent(queue.as_raw_fd(), &change, 1, std::ptr::null_mut(), 0, &now) }
            != 0
        {
            return Err(last_error());
        }
        Ok(Self { fd, queue })
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn open(parent: RawFd, name: &CStr) -> io::Result<Self> {
        let _ = (parent, name);
        Err(io::ErrorKind::Unsupported.into())
    }

    pub(super) fn stat(&self) -> io::Result<libc::stat> {
        fstat(self.fd.as_raw_fd())
    }

    /// Whether a watched change, or a queue error, was reported since the
    /// previous read. A read failure also counts as a change.
    pub(super) fn changed(&self) -> bool {
        self.changed_except(0)
    }

    /// Like [`Watch::changed`], but ignores the events in `own`, which ARC's
    /// own operation caused since the previous read. The queue accumulates
    /// flags until read, so a concurrent write in the same window still
    /// counts.
    pub(super) fn changed_except(&self, own: u32) -> bool {
        self.events().is_none_or(|flags| flags & !own != 0)
    }

    /// The flags queued since the previous read, or `None` on a read error.
    #[cfg(target_os = "macos")]
    fn events(&self) -> Option<u32> {
        // SAFETY: kevent is plain data; the kernel overwrites it on return.
        let mut event: libc::kevent = unsafe { std::mem::zeroed() };
        let now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: no change list; one writable event; the queue is open.
        let count = unsafe {
            libc::kevent(
                self.queue.as_raw_fd(),
                std::ptr::null(),
                0,
                &mut event,
                1,
                &now,
            )
        };
        match count {
            0 => Some(0),
            1 if event.flags & libc::EV_ERROR == 0 => Some(event.fflags),
            _ => None,
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn events(&self) -> Option<u32> {
        None
    }
}

/// The watch event that ARC's own move of a watched leaf produces.
#[cfg(target_os = "macos")]
pub(super) const OWN_MOVE: u32 = libc::NOTE_RENAME;
#[cfg(not(target_os = "macos"))]
pub(super) const OWN_MOVE: u32 = 0;

/// Create a private (0700) directory `name` under `parent`.
pub(super) fn make_dir_at(parent: RawFd, name: &CStr) -> io::Result<()> {
    // SAFETY: name is NUL terminated; parent stays open.
    if unsafe { libc::mkdirat(parent, name.as_ptr(), 0o700) } != 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Move `from/from_name` to `to/to_name`, never replacing an existing entry.
pub(super) fn rename_exclusive(
    from: RawFd,
    from_name: &CStr,
    to: RawFd,
    to_name: &CStr,
) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    // SAFETY: both names are NUL terminated; both descriptors stay open.
    let result = unsafe {
        libc::renameatx_np(
            from,
            from_name.as_ptr(),
            to,
            to_name.as_ptr(),
            libc::RENAME_EXCL,
        )
    };
    #[cfg(target_os = "linux")]
    // SAFETY: both names are NUL terminated; both descriptors stay open.
    let result = unsafe {
        libc::renameat2(
            from,
            from_name.as_ptr(),
            to,
            to_name.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let result = -1;
    if result != 0 {
        return Err(last_error());
    }
    Ok(())
}

pub(super) fn is_dir(stat: &libc::stat) -> bool {
    stat.st_mode & libc::S_IFMT == libc::S_IFDIR
}

pub(super) fn is_file(stat: &libc::stat) -> bool {
    stat.st_mode & libc::S_IFMT == libc::S_IFREG
}

pub(super) fn blocks(stat: &libc::stat) -> u64 {
    (stat.st_blocks.max(0) as u64).saturating_mul(arc_platform::footprint::BLOCK_BYTES)
}

/// Milliseconds since the epoch, as the inactivity scan reads `mtime`.
pub(super) fn mtime_ms(stat: &libc::stat) -> u64 {
    let seconds = u64::try_from(stat.st_mtime).unwrap_or(0);
    let nanos = u64::try_from(stat.st_mtime_nsec).unwrap_or(0);
    seconds
        .saturating_mul(1000)
        .saturating_add(nanos / 1_000_000)
}

/// Same device, inode and file type.
pub(super) fn same_entry(left: &libc::stat, right: &libc::stat) -> bool {
    left.st_dev == right.st_dev
        && left.st_ino == right.st_ino
        && left.st_mode & libc::S_IFMT == right.st_mode & libc::S_IFMT
}

/// Same entry with the same size and modification time.
pub(super) fn same_content(left: &libc::stat, right: &libc::stat) -> bool {
    same_entry(left, right)
        && left.st_size == right.st_size
        && left.st_mtime == right.st_mtime
        && left.st_mtime_nsec == right.st_mtime_nsec
}

/// Same content and the same status-change time: no write, truncate,
/// timestamp reset, chmod or link change since `right` was read.
pub(super) fn unmodified(left: &libc::stat, right: &libc::stat) -> bool {
    same_content(left, right)
        && left.st_ctime == right.st_ctime
        && left.st_ctime_nsec == right.st_ctime_nsec
}

pub(super) fn absent(directory: RawFd, name: &CStr) -> io::Result<bool> {
    match stat_at(directory, name) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

pub(super) fn create_file(parent: RawFd, name: &CStr) -> io::Result<std::fs::File> {
    // SAFETY: name is NUL terminated, parent is live and a created fd is owned.
    owned(unsafe {
        libc::openat(
            parent,
            name.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0o600 as libc::c_uint,
        )
    })
    .map(Into::into)
}

pub(super) fn open_record(parent: RawFd, name: &CStr) -> io::Result<std::fs::File> {
    // SAFETY: name is NUL terminated and parent remains open. NONBLOCK also
    // handles a FIFO substituted between stat and open.
    owned(unsafe {
        libc::openat(
            parent,
            name.as_ptr(),
            libc::O_RDONLY | libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    })
    .map(Into::into)
}

pub(super) fn sync(fd: RawFd) -> io::Result<()> {
    // SAFETY: the caller holds fd open.
    if unsafe { libc::fsync(fd) } == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}

/// Sorted names, with a hard cap and explicit end/read-error distinction.
pub(super) fn names(directory: RawFd, limit: u64) -> io::Result<Vec<CString>> {
    let fd = open_at(directory, c".")?;
    let raw = std::os::fd::IntoRawFd::into_raw_fd(fd);
    // SAFETY: raw is owned; on success the stream owns it.
    let stream = unsafe { libc::fdopendir(raw) };
    if stream.is_null() {
        let error = last_error();
        // SAFETY: fdopendir failed, so raw is still ours.
        unsafe { libc::close(raw) };
        return Err(error);
    }
    let mut found = Vec::new();
    let result = loop {
        // SAFETY: errno is local to this thread. The stream is still open.
        let entry = unsafe {
            *errno() = 0;
            libc::readdir(stream)
        };
        if entry.is_null() {
            // SAFETY: errno is local to this thread.
            break if unsafe { *errno() } == 0 {
                Ok(())
            } else {
                Err(last_error())
            };
        }
        // SAFETY: d_name is NUL terminated and valid until the next readdir.
        let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
        if !matches!(name.to_bytes(), b"." | b"..") {
            if found.len() as u64 >= limit {
                break Err(io::Error::other("directory entry limit"));
            }
            found.push(name.to_owned());
        }
    };
    // SAFETY: the stream came from fdopendir and is closed once.
    unsafe { libc::closedir(stream) };
    result?;
    found.sort_unstable();
    Ok(found)
}

#[cfg(target_os = "macos")]
pub(super) unsafe fn errno() -> *mut libc::c_int {
    // SAFETY: returns the errno location for this thread.
    unsafe { libc::__error() }
}

#[cfg(target_os = "linux")]
pub(super) unsafe fn errno() -> *mut libc::c_int {
    // SAFETY: returns the errno location for this thread.
    unsafe { libc::__errno_location() }
}
