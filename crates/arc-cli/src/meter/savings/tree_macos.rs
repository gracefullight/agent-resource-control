//! macOS ownership evidence: unique creator IDs and the marker pipe.
use super::{Member, Ownership, LIMIT};
use arc_core::process_identity::ProcessIdentity;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

// PROC_PIDUNIQIDENTIFIERINFO and struct proc_uniqidentifierinfo from
// XNU sys/proc_info.h.
const UNIQUE_IDENTIFIER_INFO: i32 = 17;
#[repr(C)]
struct UniqueInfo {
    uuid: [u8; 16],
    unique: u64,
    creator: u64,
    id_version: i32,
    reserved2: u32,
    reserved3: u64,
    reserved4: u64,
}

// PROC_PIDLISTFDS, PROX_FDTYPE_PIPE, PROC_PIDFDPIPEINFO and the size and
// pipe_handle offset of struct pipe_fdinfo from XNU sys/proc_info.h.
const LIST_FDS: i32 = 1;
const PIPE_TYPE: u32 = 6;
const PIPE_INFO: i32 = 6;
const PIPE_INFO_WORDS: usize = 184 / 8;
const PIPE_HANDLE_WORD: usize = 160 / 8;
#[repr(C)]
#[derive(Clone, Copy)]
struct FdInfo {
    fd: i32,
    kind: u32,
}

pub(super) fn prepare() {}

/// A close-on-exec pipe read end with no writer; the child duplicates it.
pub(super) fn marker() -> std::io::Result<Option<OwnedFd>> {
    let mut fds = [0; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let (read, write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    drop(write);
    if unsafe { libc::fcntl(read.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(Some(read))
}

fn pipe_handle(pid: u32, fd: i32) -> Option<u64> {
    let mut info = [0u64; PIPE_INFO_WORDS];
    let size = std::mem::size_of_val(&info) as i32;
    let written =
        unsafe { libc::proc_pidfdinfo(pid as i32, fd, PIPE_INFO, info.as_mut_ptr().cast(), size) };
    (written == size && info[PIPE_HANDLE_WORD] != 0).then_some(info[PIPE_HANDLE_WORD])
}

pub(super) fn handle(marker: &OwnedFd) -> Option<u64> {
    pipe_handle(std::process::id(), marker.as_raw_fd())
}

fn holds(pid: u32, handle: u64) -> bool {
    let mut fds = vec![FdInfo { fd: 0, kind: 0 }; 1024];
    let size = std::mem::size_of_val(fds.as_slice()) as i32;
    let written =
        unsafe { libc::proc_pidinfo(pid as i32, LIST_FDS, 0, fds.as_mut_ptr().cast(), size) };
    let count = usize::try_from(written).unwrap_or(0) / std::mem::size_of::<FdInfo>();
    fds[..count.min(fds.len())]
        .iter()
        .any(|f| f.kind == PIPE_TYPE && pipe_handle(pid, f.fd) == Some(handle))
}

fn read(pid: u32) -> Option<(u64, u64)> {
    let mut info: UniqueInfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<UniqueInfo>() as i32;
    let written = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            UNIQUE_IDENTIFIER_INFO,
            0,
            (&mut info as *mut UniqueInfo).cast(),
            size,
        )
    };
    (written == size && info.unique != 0).then_some((info.unique, info.creator))
}

pub(super) fn unique_of(pid: u32) -> Option<u64> {
    read(pid).map(|(unique, _)| unique)
}

/// Admit only a known creator or an inherited marker.
pub(super) fn owned(ownership: &Ownership, pid: u32) -> Option<u64> {
    let (unique, creator) = read(pid)?;
    if ownership.owned.contains(&unique) {
        return None;
    }
    (ownership.owned.contains(&creator) || ownership.marker.is_some_and(|h| holds(pid, h)))
        .then_some(unique)
}

pub(super) fn candidates(root: &ProcessIdentity, members: &[Member], full: bool) -> Vec<u32> {
    if full {
        return all();
    }
    std::iter::once(root.pid)
        .chain(members.iter().map(|m| m.identity.pid))
        .flat_map(children)
        .collect()
}

fn all() -> Vec<u32> {
    let mut capacity = 4096usize;
    loop {
        let mut pids = vec![0i32; capacity];
        let count = unsafe {
            libc::proc_listallpids(
                pids.as_mut_ptr().cast(),
                std::mem::size_of_val(pids.as_slice()) as i32,
            )
        };
        let count = usize::try_from(count).unwrap_or(0);
        if count >= capacity && capacity < 1 << 20 {
            capacity *= 4;
            continue;
        }
        pids.truncate(count.min(capacity));
        return pids
            .into_iter()
            .filter_map(|p| u32::try_from(p).ok().filter(|p| *p > 1))
            .collect();
    }
}

fn children(pid: u32) -> Vec<u32> {
    let mut pids = vec![0i32; LIMIT];
    let count = unsafe {
        libc::proc_listchildpids(
            pid as i32,
            pids.as_mut_ptr().cast(),
            std::mem::size_of_val(pids.as_slice()) as i32,
        )
    };
    pids.truncate(usize::try_from(count).unwrap_or(0).min(LIMIT));
    pids.into_iter()
        .filter_map(|p| u32::try_from(p).ok().filter(|p| *p > 0))
        .collect()
}
