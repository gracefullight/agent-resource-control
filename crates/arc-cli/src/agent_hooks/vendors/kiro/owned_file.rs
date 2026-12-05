//! Lane B: one journaled change of ARC-owned vendor files (Kiro's hook file,
//! DeepSeek Harness's patch layer and plugin), shared by both installers.
//!
//! The change runs under an exclusive `flock` of the directory that holds
//! the first file, so no lock sidecar is left behind. Every file is read
//! first; immediately before its write each one is read again, and a file
//! another writer changed meanwhile is refused. Writes publish through a
//! `<prefix><random>.tmp` temporary in the same directory by rename and are
//! journaled in the shared signal-masked window of
//! `install_notice::transaction`, so a failure or SIGINT/SIGTERM restores
//! every file ARC changed to its previous bytes.
use super::super::super::super::install_notice::transaction::Journal;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::{fs::OpenOptionsExt, io::AsRawFd},
    path::{Path, PathBuf},
};

const STALE: &str = "The vendor hook file changed during the update; review it and retry.";

/// An exclusive advisory lock of one directory, released on drop.
pub(crate) struct Lock {
    _directory: File,
}

impl Lock {
    pub(crate) fn directory(dir: &Path) -> Result<Self, &'static str> {
        fs::create_dir_all(dir).map_err(|_| "Cannot create the vendor hook directory.")?;
        let file = File::open(dir).map_err(|_| "Cannot open the vendor hook directory.")?;
        // SAFETY: the descriptor is open and owned by `file`.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err("Cannot lock the vendor hook directory.");
        }
        Ok(Self { _directory: file })
    }
}

/// The current bytes of `path`, `None` when it is absent.
pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>, &'static str> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Cannot read the vendor hook file."),
    }
}

/// One planned change: `previous` as read under the lock, `next` the bytes
/// to publish or `None` to remove the file.
pub(crate) struct Change {
    pub(crate) path: PathBuf,
    pub(crate) previous: Option<Vec<u8>>,
    pub(crate) next: Option<Vec<u8>>,
}

/// Apply `changes` in order in one journaled window.
pub(crate) fn commit(prefix: &'static str, changes: Vec<Change>) -> Result<(), &'static str> {
    let mut journal = Journal::begin(prefix);
    let result = (|| {
        for change in &changes {
            if change.previous == change.next {
                continue;
            }
            if read(&change.path)? != change.previous {
                return Err(STALE);
            }
            match &change.next {
                Some(bytes) => {
                    journal.publish(&change.path, change.previous.clone(), bytes, || {
                        publish(&change.path, prefix, bytes)
                    })?
                }
                None => {
                    match fs::remove_file(&change.path) {
                        Ok(()) => {}
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(_) => return Err("Cannot remove the vendor hook file."),
                    }
                    journal.record(&change.path, change.previous.clone(), None)?;
                }
            }
        }
        Ok(())
    })();
    journal.finish(result)
}

/// Publish `bytes` at `path` through a temporary renamed over it; an
/// existing file keeps its permission bits, a new one is 0600.
fn publish(path: &Path, prefix: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let parent = path.parent().ok_or("Invalid vendor hook file path.")?;
    fs::create_dir_all(parent).map_err(|_| "Cannot create the vendor hook directory.")?;
    let random = arc_core::process_identity::random_job_id()
        .map_err(|_| "Cannot allocate a vendor hook temporary file.")?;
    let temporary = parent.join(format!("{prefix}{random}.tmp"));
    let result = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.flush()?;
        if let Ok(current) = fs::metadata(path) {
            file.set_permissions(current.permissions())?;
        }
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
        return Err("Cannot write the vendor hook file.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_published_and_removed_and_a_stale_file_is_refused() {
        let dir = std::env::temp_dir().join(format!(
            "arc-owned-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let path = dir.join("arc-guard.json");
        let lock = Lock::directory(&dir).unwrap();
        let change = |previous: Option<&[u8]>, next: Option<&[u8]>| Change {
            path: path.clone(),
            previous: previous.map(<[u8]>::to_vec),
            next: next.map(<[u8]>::to_vec),
        };
        commit(".arc-test-", vec![change(None, Some(b"one"))]).unwrap();
        assert_eq!(read(&path).unwrap().as_deref(), Some(&b"one"[..]));
        // Another writer's edit since the read is kept, never overwritten.
        let refused = commit(".arc-test-", vec![change(Some(b"zero"), Some(b"two"))]);
        assert!(refused.unwrap_err().contains("changed during the update"));
        assert_eq!(read(&path).unwrap().as_deref(), Some(&b"one"[..]));
        commit(".arc-test-", vec![change(Some(b"one"), None)]).unwrap();
        assert_eq!(read(&path).unwrap(), None);
        drop(lock);
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            0,
            "no temporary is left"
        );
        fs::remove_dir(&dir).unwrap();
    }
}
