//! TRF-020: the bounded per-job spool of a coalescible running twin.
//!
//! Only a granted Test, Lint or Typecheck job with a known source tree and
//! coalescible I/O asks the daemon for its spool (`open_spool`); with no
//! answer nothing changes. Otherwise the child's stdout and stderr become
//! pipes that this wrapper forwards byte for byte to its own descriptors 1
//! and 2 and copies into `<ARC data dir>/spools/<job id>/{stdout,stderr}`
//! (directory 0700, files 0600) until the internal byte limit
//! (`coalesce_spool_max_bytes`) is reached; past it the spool is marked
//! overflowed and is never replayed, while forwarding continues. If this
//! wrapper can no longer write a stream it stops reading it, so the child
//! sees the closed pipe exactly as it would have. After the child exits and
//! both streams drain, `close_spool` reports the spool; with no joiner, or
//! on any failure, the files are removed.
use super::coalesce::call;
use arc_ipc::jobs::{JobId, ProcessIdentity};
use serde_json::json;
use std::{
    fs::{DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

/// How long the streams may stay open after the child exited (a background
/// descendant holding them) before the spool counts as incomplete.
const DRAIN: Duration = Duration::from_secs(2);
const MAX_SAFE: u64 = 9_007_199_254_740_991;

/// One child stream: its read end, the descriptor it is forwarded to and
/// its spool file.
type Stream = (Option<Box<dyn Read + Send>>, i32, File);

pub(super) struct Spool {
    dir: PathBuf,
    files: Option<(File, File)>,
    limit: u64,
    written: Arc<AtomicU64>,
    overflowed: Arc<AtomicBool>,
    done: Option<mpsc::Receiver<()>>,
    pumps: usize,
    keep: bool,
}

/// `<directory of the ARC database>/spools/<job id>`, with the directory
/// resolved as SQLite resolves the database path the daemon records.
pub(super) fn directory(job: &JobId) -> Option<PathBuf> {
    let database = arc_core::database_path().ok()?;
    Some(
        database
            .parent()?
            .canonicalize()
            .ok()?
            .join("spools")
            .join(job.as_str()),
    )
}

impl Spool {
    /// Open the spool and give `command` piped stdout and stderr, or `None`
    /// (nothing changes) without the daemon's answer or the files.
    pub(super) fn open(
        socket: &Path,
        job: &JobId,
        observer: &ProcessIdentity,
        command: &mut Command,
    ) -> Option<Self> {
        let reply = call(
            socket,
            json!({"op": "open_spool", "job_id": job, "observer": observer}),
            None,
        )?;
        let dir = directory(job)?;
        let limit = reply["max_bytes"].as_u64().filter(|limit| *limit >= 1)?;
        if reply["spool_path"].as_str().map(Path::new) != Some(dir.as_path()) {
            return None;
        }
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir.parent()?)
            .ok()?;
        DirBuilder::new().mode(0o700).create(&dir).ok()?;
        let mut spool = Self {
            dir,
            files: None,
            limit,
            written: Arc::default(),
            overflowed: Arc::default(),
            done: None,
            pumps: 0,
            keep: false,
        };
        let file = |name| {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(spool.dir.join(name))
                .ok()
        };
        spool.files = Some((file("stdout")?, file("stderr")?));
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        Some(spool)
    }

    /// Start one pump per stream; the child already holds the pipes.
    pub(super) fn start(&mut self, child: &mut Child) {
        let (send, receive) = mpsc::channel();
        let Some((out_file, err_file)) = self.files.take() else {
            return;
        };
        let streams: [Stream; 2] = [
            (child.stdout.take().map(|s| Box::new(s) as _), 1, out_file),
            (child.stderr.take().map(|s| Box::new(s) as _), 2, err_file),
        ];
        for (reader, fd, file) in streams {
            let Some(reader) = reader else {
                self.overflowed.store(true, Ordering::Relaxed);
                continue;
            };
            let (written, overflowed, limit, send) = (
                self.written.clone(),
                self.overflowed.clone(),
                self.limit,
                send.clone(),
            );
            self.pumps += 1;
            std::thread::spawn(move || {
                pump(reader, fd, file, &written, &overflowed, limit);
                let _ = send.send(());
            });
        }
        self.done = Some(receive);
    }

    /// After the child exited: drain, then report the spool to the daemon.
    pub(super) fn finish(mut self, socket: &Path, job: &JobId, observer: &ProcessIdentity) {
        if let Some(done) = self.done.take() {
            for _ in 0..self.pumps {
                if done.recv_timeout(DRAIN).is_err() {
                    self.overflowed.store(true, Ordering::Relaxed);
                    break;
                }
            }
        } else {
            self.overflowed.store(true, Ordering::Relaxed);
        }
        let reply = call(
            socket,
            json!({
                "op": "close_spool",
                "job_id": job,
                "observer": observer,
                "byte_count": self.written.load(Ordering::Relaxed).min(MAX_SAFE),
                "overflowed": self.overflowed.load(Ordering::Relaxed),
            }),
            None,
        );
        self.keep = reply.is_some_and(|reply| reply["joiners"].as_u64().is_some_and(|n| n > 0));
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

fn pump(
    mut from: Box<dyn Read + Send>,
    fd: i32,
    mut file: File,
    written: &AtomicU64,
    overflowed: &AtomicBool,
    limit: u64,
) {
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let chunk = match from.read(&mut buffer) {
            Ok(0) => return,
            Ok(n) => &buffer[..n],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => {
                overflowed.store(true, Ordering::Relaxed);
                return;
            }
        };
        if !overflowed.load(Ordering::Relaxed) {
            let total =
                written.fetch_add(chunk.len() as u64, Ordering::Relaxed) + chunk.len() as u64;
            if total > limit || file.write_all(chunk).is_err() {
                overflowed.store(true, Ordering::Relaxed);
            }
        }
        if write_fd(fd, chunk).is_err() {
            // Dropping the read end gives the child the closed stream.
            overflowed.store(true, Ordering::Relaxed);
            return;
        }
    }
}

/// Write every byte to `fd`, waiting while a shared non-blocking descriptor
/// is full; any other error ends the write.
pub(super) fn write_fd(fd: i32, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        // SAFETY: the pointer and length describe the live slice.
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n >= 0 {
            bytes = &bytes[n as usize..];
            continue;
        }
        let error = io::Error::last_os_error();
        match error.kind() {
            io::ErrorKind::Interrupted => (),
            io::ErrorKind::WouldBlock => {
                let mut ready = libc::pollfd {
                    fd,
                    events: libc::POLLOUT,
                    revents: 0,
                };
                // SAFETY: one valid pollfd for the duration of the call.
                unsafe { libc::poll(&mut ready, 1, -1) };
            }
            _ => return Err(error),
        }
    }
    Ok(())
}
