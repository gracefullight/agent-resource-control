//! Look for live references by device/inode after isolation. A process can
//! still write through an open descriptor or a shared mapping after rename,
//! so looking up the old path again would miss precisely those references.
//!
//! One process listing is not enough: a listed process can fork after the
//! listing, leave its descriptor with the unlisted child and close its own
//! copy before it is inspected. Inspect newly listed processes as well to
//! catch those references before any member is purged. This is an early
//! check only: a descriptor can move to a previously inspected process or
//! be queued in a Unix socket. Guarded unlink checks the vnode in the kernel.
use super::snapshot::FileId;
use std::time::Instant;

#[cfg(target_os = "macos")]
pub(crate) use mac::unused;

#[cfg(not(target_os = "macos"))]
pub(crate) fn unused(
    _ids: &FileId,
    _deadline: Instant,
    _after_listing: &mut dyn FnMut(),
) -> Option<bool> {
    None
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{FileId, Instant};
    use crate::sweep::project::remove::sys::errno;
    use libc::{c_int, pid_t, vnode_info, vnode_info_path};
    use std::{collections::HashSet, io, mem::size_of, ptr};

    const PROC_UID_ONLY: u32 = 4;
    const PROC_PIDFDVNODEINFO: c_int = 1;
    // This Darwin flavor skips anonymous regions, as used by libproc's
    // proc_listpidspath to look up memory-mapped files.
    const PROC_PIDREGIONPATHINFO2: c_int = 22;
    const MAX_DESCRIPTORS: usize = 262_144;
    const MAX_REGIONS: usize = 8192;

    #[repr(C)]
    struct FileInfo {
        openflags: u32,
        status: u32,
        offset: libc::off_t,
        kind: i32,
        guardflags: u32,
    }

    #[repr(C)]
    struct VnodeFd {
        file: FileInfo,
        vnode: vnode_info,
    }

    #[repr(C)]
    struct RegionWithPath {
        protection: [u32; 4],
        offset: u64,
        stats: [u32; 14],
        address: u64,
        size: u64,
        vnode: vnode_info_path,
    }

    pub(crate) fn unused(
        ids: &FileId,
        deadline: Instant,
        after_listing: &mut dyn FnMut(),
    ) -> Option<bool> {
        let mut inspected = HashSet::<(pid_t, u64, u64)>::new();
        let mut first = true;
        loop {
            let pids = list()?;
            if std::mem::take(&mut first) {
                after_listing();
            }
            // In listing order: a pid to inspect, or the outcome that a
            // sequential walk would have returned at that position.
            let mut work = Vec::<Step>::new();
            for pid in pids {
                if Instant::now() >= deadline {
                    work.push(Step::Done(None));
                    break;
                }
                // Read the start time first: a reused pid inspected under an
                // older key reappears with its own key and is inspected again.
                let started = match read_info::<libc::proc_bsdinfo>(pid, libc::PROC_PIDTBSDINFO, 0)
                {
                    Ok(info) => (pid, info.pbi_start_tvsec, info.pbi_start_tvusec),
                    // An exited process holds nothing; its children are listed next.
                    Err(error) if gone(&error) => continue,
                    Err(_) => {
                        work.push(Step::Done(None));
                        break;
                    }
                };
                if inspected.insert(started) {
                    work.push(Step::Inspect(pid));
                }
            }
            if work.is_empty() {
                return Some(true);
            }
            if let Some(outcome) = first_blocking(&work, ids, deadline) {
                return outcome;
            }
        }
    }

    enum Step {
        Inspect(pid_t),
        Done(Option<bool>),
    }

    /// Inspect the listed processes on a few threads and return what the
    /// sequential walk would: the outcome at the first position, in listing
    /// order, that is not "no reference" (a reference or an unverifiable
    /// process), or `None` when every position is clear. Positions after a
    /// known blocking one are skipped; every earlier position still runs.
    fn first_blocking(work: &[Step], ids: &FileId, deadline: Instant) -> Option<Option<bool>> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        const WORKERS: usize = 4;
        let first = AtomicUsize::new(usize::MAX);
        let mut outcomes: Vec<Option<Option<bool>>> = (0..work.len()).map(|_| None).collect();
        let workers = std::thread::available_parallelism()
            .map_or(1, |count| count.get())
            .clamp(1, WORKERS)
            .min(work.len());
        let found: Vec<Vec<(usize, Option<bool>)>> = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..workers)
                .map(|worker| {
                    let first = &first;
                    scope.spawn(move || {
                        let mut fds = Vec::<libc::proc_fdinfo>::with_capacity(
                            arc_platform::open_files::MAX_DESCRIPTORS,
                        );
                        let mut blocking = Vec::new();
                        for index in (worker..work.len()).step_by(workers) {
                            if index > first.load(Ordering::SeqCst) {
                                break;
                            }
                            let outcome = match work[index] {
                                Step::Done(outcome) => outcome,
                                Step::Inspect(pid) => {
                                    match no_references(pid, ids, &mut fds, deadline) {
                                        Ok(true) => continue,
                                        Ok(false) => Some(false),
                                        Err(_) => None,
                                    }
                                }
                            };
                            first.fetch_min(index, Ordering::SeqCst);
                            blocking.push((index, outcome));
                        }
                        blocking
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| job.join().expect("staged activity worker"))
                .collect()
        });
        for (index, outcome) in found.into_iter().flatten() {
            outcomes[index] = Some(outcome);
        }
        outcomes.into_iter().flatten().next()
    }

    fn list() -> Option<Vec<pid_t>> {
        let mut pids = vec![0; arc_platform::process_scan::MAX_SCAN_PROCESSES];
        let bytes = std::mem::size_of_val(pids.as_slice()) as c_int;
        // SAFETY: pids is writable for bytes, and geteuid has no preconditions.
        let found = unsafe {
            libc::proc_listpids(
                PROC_UID_ONLY,
                libc::geteuid(),
                pids.as_mut_ptr().cast(),
                bytes,
            )
        };
        if found <= 0 || found >= bytes || !(found as usize).is_multiple_of(size_of::<pid_t>()) {
            return None;
        }
        pids.truncate(found as usize / size_of::<pid_t>());
        pids.retain(|pid| *pid > 0);
        Some(pids)
    }

    fn has(ids: &FileId, info: &vnode_info) -> bool {
        ids.contains(&(info.vi_stat.vst_dev as libc::dev_t, info.vi_stat.vst_ino))
    }

    fn gone(error: &io::Error) -> bool {
        error.raw_os_error() == Some(libc::ESRCH)
    }

    fn no_references(
        pid: pid_t,
        ids: &FileId,
        fds: &mut Vec<libc::proc_fdinfo>,
        deadline: Instant,
    ) -> io::Result<bool> {
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "staged activity"));
            }
            let bytes = (fds.capacity() * size_of::<libc::proc_fdinfo>()) as c_int;
            // SAFETY: the buffer is writable for bytes; errno is thread-local.
            let result = unsafe {
                *errno() = 0;
                libc::proc_pidinfo(
                    pid,
                    libc::PROC_PIDLISTFDS,
                    0,
                    fds.as_mut_ptr().cast(),
                    bytes,
                )
            };
            if result == 0 {
                let error = io::Error::last_os_error();
                if gone(&error) {
                    return Ok(true);
                }
                if error.raw_os_error().unwrap_or(0) != 0 {
                    return Err(error);
                }
            }
            if result < 0
                || result > bytes
                || !(result as usize).is_multiple_of(size_of::<libc::proc_fdinfo>())
            {
                return Err(io::Error::other("incomplete descriptor inventory"));
            }
            if result < bytes {
                // SAFETY: proc_pidinfo initialized this many complete records.
                unsafe { fds.set_len(result as usize / size_of::<libc::proc_fdinfo>()) };
                break;
            }
            let capacity = fds.capacity();
            if capacity >= MAX_DESCRIPTORS {
                return Err(io::Error::other("descriptor inventory limit"));
            }
            fds.clear();
            fds.reserve_exact((capacity * 2).min(MAX_DESCRIPTORS));
        }
        for fd in fds
            .iter()
            .filter(|fd| fd.proc_fdtype == libc::PROX_FDTYPE_VNODE as u32)
        {
            let mut info = std::mem::MaybeUninit::<VnodeFd>::uninit();
            let size = size_of::<VnodeFd>() as c_int;
            // SAFETY: info is writable for size, and the pid and fd were listed by the kernel.
            let read = unsafe {
                libc::proc_pidfdinfo(
                    pid,
                    fd.proc_fd,
                    PROC_PIDFDVNODEINFO,
                    info.as_mut_ptr().cast(),
                    size,
                )
            };
            if read != size {
                let error = io::Error::last_os_error();
                if gone(&error) {
                    return Ok(true);
                }
                let code = error.raw_os_error();
                if read == 0 && matches!(code, Some(libc::EBADF | libc::ENOENT)) {
                    continue;
                }
                // Darwin checks the same PIDFDINFO privilege (flavor 1) when
                // listing these descriptors and when reading this vnode. Here
                // a vnode-level stat denial can apply to an unrelated protected
                // file. Every staged vnode must pass our own stat before purge.
                if read == 0 && matches!(code, Some(libc::EACCES | libc::EPERM)) {
                    continue;
                }
                return Err(error);
            }
            // SAFETY: the matching byte count means the kernel initialized info.
            if has(ids, &unsafe { info.assume_init() }.vnode) {
                return Ok(false);
            }
        }
        match read_info::<libc::proc_vnodepathinfo>(pid, libc::PROC_PIDVNODEPATHINFO, 0) {
            Ok(path) if has(ids, &path.pvi_cdir.vip_vi) || has(ids, &path.pvi_rdir.vip_vi) => {
                return Ok(false)
            }
            Ok(_) => {}
            Err(error) if gone(&error) => return Ok(true),
            Err(error) => return Err(error),
        }
        let mut address = 0;
        for _ in 0..MAX_REGIONS {
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "staged activity"));
            }
            let region = match read_info::<RegionWithPath>(pid, PROC_PIDREGIONPATHINFO2, address) {
                Ok(region) => region,
                Err(error) if gone(&error) || error.raw_os_error() == Some(libc::EINVAL) => {
                    return Ok(true)
                }
                Err(error) => {
                    return Err(io::Error::other(format!("region at {address}: {error}")))
                }
            };
            if has(ids, &region.vnode.vip_vi) {
                return Ok(false);
            }
            match region.address.checked_add(region.size) {
                Some(next) if next > address => address = next,
                _ => return Err(io::Error::other("invalid region range")),
            }
        }
        Err(io::Error::other("region limit"))
    }

    fn read_info<T>(pid: pid_t, flavor: c_int, arg: u64) -> io::Result<T> {
        let mut info = std::mem::MaybeUninit::<T>::uninit();
        let size = size_of::<T>() as c_int;
        // SAFETY: info is writable for size; T is the plain-data output for flavor.
        match unsafe { libc::proc_pidinfo(pid, flavor, arg, ptr::from_mut(&mut info).cast(), size) }
        {
            bytes if bytes == size => {
                // SAFETY: the kernel initialized the whole output.
                Ok(unsafe { info.assume_init() })
            }
            0 => Err(io::Error::last_os_error()),
            _ => Err(io::Error::other("incomplete proc_pidinfo")),
        }
    }

    /// The parallel walk returns what the sequential walk returned: the
    /// first blocking position in listing order, never a later one.
    #[cfg(test)]
    mod tests {
        use super::{first_blocking, FileId, Instant, Step};
        use std::{
            fs::File,
            os::unix::fs::MetadataExt,
            path::PathBuf,
            process::{Child, Command, Stdio},
            time::Duration,
        };

        /// A file this process holds open (close-on-exec, so children do not).
        struct Held(PathBuf, File, FileId);
        impl Held {
            fn new() -> Self {
                let path = std::env::temp_dir().join(format!(
                    "arc-activity-{}-{}",
                    std::process::id(),
                    arc_core::process_identity::random_job_id().unwrap()
                ));
                let file = File::create(&path).unwrap();
                let metadata = file.metadata().unwrap();
                let ids = FileId::from([(metadata.dev() as libc::dev_t, metadata.ino())]);
                Self(path, file, ids)
            }
        }
        impl Drop for Held {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }

        /// A live process that references nothing staged.
        struct Clear(Child);
        impl Drop for Clear {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        fn walk(len: usize, clear: libc::pid_t, at: &[(usize, Step)]) -> Vec<Step> {
            let mut work: Vec<Step> = (0..len).map(|_| Step::Inspect(clear)).collect();
            for (index, step) in at {
                work[*index] = match step {
                    Step::Inspect(pid) => Step::Inspect(*pid),
                    Step::Done(outcome) => Step::Done(*outcome),
                };
            }
            work
        }

        #[test]
        fn the_first_blocking_position_in_listing_order_decides() {
            let held = Held::new();
            let _open = &held.1;
            let ids = &held.2;
            let clear = Clear(
                Command::new("/bin/sleep")
                    .arg("600")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            let other = clear.0.id() as libc::pid_t;
            let me = std::process::id() as libc::pid_t;
            let deadline = Instant::now() + Duration::from_secs(60);
            // All clear: the sequential walk would list again.
            assert_eq!(first_blocking(&walk(40, other, &[]), ids, deadline), None);
            // A reference before an unverifiable position is a reference...
            let work = walk(40, other, &[(9, Step::Inspect(me)), (30, Step::Done(None))]);
            assert_eq!(first_blocking(&work, ids, deadline), Some(Some(false)));
            // ...and an unverifiable position before a reference is unverified.
            let work = walk(40, other, &[(9, Step::Done(None)), (30, Step::Inspect(me))]);
            assert_eq!(first_blocking(&work, ids, deadline), Some(None));
            // Position 0 always runs, while another worker settles position 1
            // at once: both are blocking and the earlier one decides.
            let work = walk(40, other, &[(0, Step::Inspect(me)), (1, Step::Done(None))]);
            assert_eq!(first_blocking(&work, ids, deadline), Some(Some(false)));
            // An expired deadline leaves inspected positions unverifiable.
            let expired = Instant::now() - Duration::from_millis(1);
            assert_eq!(
                first_blocking(&walk(4, other, &[]), ids, expired),
                Some(None)
            );
        }
    }
}
