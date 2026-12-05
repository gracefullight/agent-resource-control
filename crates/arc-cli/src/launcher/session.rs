//! Lane A: the launched session's `adapter.observe.v1` reports (D3).
//!
//! `opened` is sent before the agent starts. `closed` is sent by a small
//! watcher forked before anything else: it leaves the launcher's session
//! and process group, holds no standard stream, and waits for the read end
//! of a close-on-exec pipe whose only write end the launcher holds. The
//! pipe reads end-of-file when the launcher exits by any path, including a
//! re-raised signal, so `closed` follows the job's completion. Each report
//! is one bounded request; an unreachable or older daemon costs the run
//! nothing (fail-open). The session key is random per launch and is never
//! a vendor's own session id.
use arc_ipc::{
    audit::{AdapterObservation, SessionEvent, OPERATION_ADAPTER_OBSERVATION},
    client::Session,
    jobs::usage::{SessionKey, Vendor},
    Request,
};
use std::time::{Duration, Instant};

const REPORT_BUDGET: Duration = Duration::from_millis(500);

/// A fresh 64-hex session key.
pub(super) fn key() -> Option<SessionKey> {
    let random = || arc_core::process_identity::random_job_id().ok();
    SessionKey::try_from(format!("{}{}", random()?, random()?)).ok()
}

/// Send one session observation; failures are silent.
pub(super) fn report(vendor: Vendor, key: &SessionKey, event: SessionEvent) {
    let Ok(socket) = arc_core::socket_path() else {
        return;
    };
    let deadline = Instant::now() + REPORT_BUDGET;
    let Ok(mut session) = Session::connect_until(&socket, deadline, &|| false, None) else {
        return;
    };
    let observation = AdapterObservation::Session {
        vendor,
        event,
        session_key: key.clone(),
    };
    let Ok(payload) = serde_json::to_value(observation) else {
        return;
    };
    let mut request = Request::new("arc-launch-session", OPERATION_ADAPTER_OBSERVATION);
    request.payload = payload;
    let _ = session.exchange(&request, &|| false);
}

/// Fork the watcher that reports `closed` once this process has exited.
/// Without a pipe or a fork the session simply stays open in the record.
pub(super) fn watch_close(vendor: Vendor, key: &SessionKey) {
    let mut fds = [0; 2];
    // SAFETY: `fds` has room for both descriptors.
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return;
    }
    let [read, write] = fds;
    // SAFETY: fcntl and close only change this process's descriptor table.
    // The write end is close-on-exec, so the agent never inherits it.
    unsafe {
        if libc::fcntl(write, libc::F_SETFD, libc::FD_CLOEXEC) != 0
            || libc::fcntl(read, libc::F_SETFD, libc::FD_CLOEXEC) != 0
        {
            libc::close(read);
            libc::close(write);
            return;
        }
    }
    // SAFETY: called before this process starts any thread, so the child
    // is a complete single-threaded copy.
    match unsafe { libc::fork() } {
        0 => {
            // SAFETY: the watcher only rearranges its own descriptors and
            // signal dispositions, then blocks on its pipe.
            unsafe {
                libc::close(write);
                libc::setsid();
                for signal in [
                    libc::SIGHUP,
                    libc::SIGINT,
                    libc::SIGQUIT,
                    libc::SIGTERM,
                    libc::SIGPIPE,
                ] {
                    libc::signal(signal, libc::SIG_IGN);
                }
                let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
                if null >= 0 {
                    for fd in 0..3 {
                        libc::dup2(null, fd);
                    }
                    if null > 2 {
                        libc::close(null);
                    }
                }
                let mut byte = 0u8;
                while libc::read(read, (&mut byte as *mut u8).cast(), 1) != 0 {
                    if std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
                        break;
                    }
                }
            }
            report(vendor, key, SessionEvent::Closed);
            // SAFETY: _exit skips the launcher's inherited exit handlers.
            unsafe { libc::_exit(0) }
        }
        pid if pid > 0 => {
            // SAFETY: the parent keeps only the write end.
            unsafe { libc::close(read) };
            // The write end stays open until this process exits.
            let _ = write;
        }
        _ => {
            // SAFETY: no watcher exists; release both ends.
            unsafe {
                libc::close(read);
                libc::close(write);
            }
        }
    }
}
