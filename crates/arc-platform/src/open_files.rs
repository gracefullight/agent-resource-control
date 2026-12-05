//! The paths of the files a process holds open (Project Sweep, SWP-030
//! condition 3): `PROC_PIDLISTFDS` names its descriptors and, for each
//! vnode descriptor, `PROC_PIDFDVNODEPATHINFO` reads the kernel's path of
//! the open vnode. The process identity is revalidated before and after the
//! read, so a recycled PID is never attributed. Read-only: no signal, no
//! subprocess; nothing read here is logged or stored.
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use std::path::PathBuf;

/// Descriptors read at most per process.
pub const MAX_DESCRIPTORS: usize = 4096;

/// The open vnode paths of `identity`, only while that very process is alive
/// before and after the read. `None` when it could not be read (exited,
/// denied or another user's process).
pub fn open_paths(identity: &ProcessIdentity) -> Option<Vec<PathBuf>> {
    if probe_live(identity) != IdentityStatus::VerifiedMatch {
        return None;
    }
    let paths = native::open_paths(identity.pid)?;
    (probe_live(identity) == IdentityStatus::VerifiedMatch).then_some(paths)
}

#[cfg(target_os = "macos")]
mod native {
    use super::MAX_DESCRIPTORS;
    use std::{
        ffi::{CStr, OsStr},
        mem::size_of,
        os::unix::ffi::OsStrExt,
        path::PathBuf,
    };

    /// `PROC_PIDFDVNODEPATHINFO` from `<sys/proc_info.h>`; not in `libc`.
    const PROC_PIDFDVNODEPATHINFO: libc::c_int = 2;

    /// `struct proc_fileinfo` from `<sys/proc_info.h>`.
    #[repr(C)]
    struct ProcFileInfo {
        fi_openflags: u32,
        fi_status: u32,
        fi_offset: libc::off_t,
        fi_type: i32,
        fi_guardflags: u32,
    }

    /// `struct vnode_fdinfowithpath` from `<sys/proc_info.h>`.
    #[repr(C)]
    struct VnodeFdInfoWithPath {
        pfi: ProcFileInfo,
        pvip: libc::vnode_info_path,
    }

    pub(super) fn open_paths(pid: u32) -> Option<Vec<PathBuf>> {
        let pid = libc::c_int::try_from(pid).ok()?;
        let mut fds: Vec<libc::proc_fdinfo> = Vec::with_capacity(MAX_DESCRIPTORS);
        let capacity =
            libc::c_int::try_from(MAX_DESCRIPTORS * size_of::<libc::proc_fdinfo>()).ok()?;
        // SAFETY: the buffer is writable for `capacity` bytes.
        let bytes = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDLISTFDS,
                0,
                fds.as_mut_ptr().cast(),
                capacity,
            )
        };
        if bytes <= 0
            || bytes >= capacity
            || !(bytes as usize).is_multiple_of(size_of::<libc::proc_fdinfo>())
        {
            return None;
        }
        // SAFETY: the kernel initialized `bytes` bytes of whole records.
        unsafe { fds.set_len(bytes as usize / size_of::<libc::proc_fdinfo>()) };
        let mut paths = Vec::new();
        for fd in fds
            .iter()
            .filter(|fd| fd.proc_fdtype == libc::PROX_FDTYPE_VNODE as u32)
        {
            // SAFETY: a zeroed plain-data struct is a valid output buffer.
            let mut info: VnodeFdInfoWithPath = unsafe { std::mem::zeroed() };
            let size = libc::c_int::try_from(size_of::<VnodeFdInfoWithPath>()).ok()?;
            // SAFETY: `info` is writable for `size` bytes.
            let read = unsafe {
                libc::proc_pidfdinfo(
                    pid,
                    fd.proc_fd,
                    PROC_PIDFDVNODEPATHINFO,
                    (&mut info as *mut VnodeFdInfoWithPath).cast(),
                    size,
                )
            };
            if read != size {
                // Closed between the two reads, or not readable: skip it.
                continue;
            }
            // SAFETY: `vip_path` is MAXPATHLEN contiguous `c_char`s.
            let raw: &[u8] = unsafe {
                std::slice::from_raw_parts(
                    info.pvip.vip_path.as_ptr().cast::<u8>(),
                    std::mem::size_of_val(&info.pvip.vip_path),
                )
            };
            if let Ok(path) = CStr::from_bytes_until_nul(raw) {
                let path = path.to_bytes();
                if path.first() == Some(&b'/') {
                    paths.push(PathBuf::from(OsStr::from_bytes(path)));
                }
            }
        }
        Some(paths)
    }
}

#[cfg(not(target_os = "macos"))]
mod native {
    use std::path::PathBuf;
    pub(super) fn open_paths(pid: u32) -> Option<Vec<PathBuf>> {
        let entries = std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
        Some(
            entries
                .take(super::MAX_DESCRIPTORS)
                .filter_map(|entry| std::fs::read_link(entry.ok()?.path()).ok())
                .filter(|path| path.is_absolute())
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn an_open_file_of_this_process_is_listed_and_a_recycled_identity_is_not() {
        let dir = std::env::temp_dir().join(format!("arc-open-files-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = fs::canonicalize(&dir).unwrap().join("held");
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(b"x").unwrap();
        let me = ProcessIdentity::capture(std::process::id()).unwrap();
        let paths = open_paths(&me).unwrap();
        assert!(paths.contains(&path), "{paths:?}");
        drop(file);
        assert!(!open_paths(&me).unwrap().contains(&path));
        let mut recycled = me.clone();
        recycled.start_token.push('0');
        assert_eq!(open_paths(&recycled), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
