//! Background priority of the cadence's blocking filesystem work
//! (SWP-027: the project scan is a low-priority system pass).
/// macOS thread background state (low CPU and I/O priority) for one
/// blocking job; restored on drop because blocking threads are reused.
///
/// **Test seam.** With `ARC_SWEEP_PRIORITY_FILE` set to an absolute path,
/// each entry appends one line `background <state>`, where `<state>` is the
/// thread's background state read back from the kernel after the change
/// (`1` backgrounded, `0` not, `-1` the call failed). Unset in production:
/// nothing is read or written.
pub(crate) struct Background;
const PRIORITY_FILE_ENV: &str = "ARC_SWEEP_PRIORITY_FILE";
impl Background {
    pub(crate) fn enter() -> Self {
        #[cfg(target_os = "macos")]
        // SAFETY: setpriority on the calling thread only.
        let state = unsafe {
            if libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, libc::PRIO_DARWIN_BG) == 0 {
                libc::getpriority(libc::PRIO_DARWIN_THREAD, 0)
            } else {
                -1
            }
        };
        #[cfg(not(target_os = "macos"))]
        let state = -1;
        record_priority(state);
        Self
    }
}

fn record_priority(state: i32) {
    use std::io::Write;
    let Some(path) = std::env::var_os(PRIORITY_FILE_ENV)
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
    else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "background {state}");
    }
}
impl Drop for Background {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        // SAFETY: setpriority on the calling thread only.
        unsafe {
            libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, 0);
        }
    }
}
