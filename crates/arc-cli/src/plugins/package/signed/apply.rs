//! Replace an installed package with verified files in one journaled
//! window (`install_notice/transaction.rs`, shared with the hook and
//! package installers). Inside the window ARC takes an exclusive advisory
//! lock on the installed package directory, so two updates never interleave,
//! and checks that the installed bytes are still the ones it reviewed. A
//! contended lock is reported and waited for; SIGINT or SIGTERM while
//! waiting, or anywhere in the window, cancels the update and restores
//! every previous byte. Each written or deleted file is reported on stderr
//! as it happens. Nothing is created inside the package except the
//! verified files; directories ARC created are removed again on failure,
//! and directories a removed file leaves empty are pruned on success.
use super::PackageFile;
use crate::hooks::install_notice::transaction::Journal;
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    time::Duration,
};

/// Temporary files of an update, named as the install core names its own.
const TEMP_PREFIX: &str = ".arc-package-";
/// How often a contended lock is retried while signals are watched.
const LOCK_RETRY: Duration = Duration::from_millis(20);

/// One replacement: the installed files and the verified ones.
pub(crate) struct Plan<'a> {
    pub(crate) root: &'a Path,
    pub(crate) previous: Vec<PackageFile>,
    pub(crate) next: Vec<PackageFile>,
}

impl<'a> Plan<'a> {
    pub(crate) fn new(root: &'a Path, previous: Vec<PackageFile>, next: Vec<PackageFile>) -> Self {
        Self {
            root,
            previous,
            next,
        }
    }

    fn previous_map(&self) -> BTreeMap<&str, &[u8]> {
        self.previous
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
            .collect()
    }

    /// Changed or added files, then removed files.
    fn changes(&self) -> (Vec<&PackageFile>, Vec<&PackageFile>) {
        let previous = self.previous_map();
        let written = self
            .next
            .iter()
            .filter(|(path, bytes)| previous.get(path.as_str()) != Some(&bytes.as_slice()))
            .collect();
        let removed = self
            .previous
            .iter()
            .filter(|(path, _)| !self.next.iter().any(|(next, _)| next == path))
            .collect();
        (written, removed)
    }

    pub(crate) fn is_empty(&self) -> bool {
        let (written, removed) = self.changes();
        written.is_empty() && removed.is_empty()
    }

    /// The files the update changes, adds and removes.
    pub(crate) fn describe(&self) -> String {
        let previous = self.previous_map();
        let (written, removed) = self.changes();
        let mut text = format!(
            "Replacing the installed package at {}:\n",
            self.root.display()
        );
        for (path, _) in written {
            let verb = if previous.contains_key(path.as_str()) {
                "changed"
            } else {
                "added"
            };
            let _ = writeln!(text, "  {verb}: {path}");
        }
        for (path, _) in removed {
            let _ = writeln!(text, "  removed: {path}");
        }
        text
    }
}

/// An exclusive advisory lock on the installed package directory.
struct Lock(File);

impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: the descriptor is open until the File drops after this.
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

/// A SIGINT or SIGTERM pending for this thread or the process.
fn signal_pending() -> bool {
    let mut pending = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: sigemptyset initialises the set before sigpending fills it,
    // and sigismember reads the initialised set.
    unsafe {
        libc::sigemptyset(pending.as_mut_ptr());
        if libc::sigpending(pending.as_mut_ptr()) != 0 {
            return false;
        }
        let pending = pending.assume_init();
        libc::sigismember(&pending, libc::SIGINT) == 1
            || libc::sigismember(&pending, libc::SIGTERM) == 1
    }
}

/// Take the lock on `root`; `Ok(None)` when a signal cancelled the wait.
fn lock(root: &Path, out: &mut dyn Write) -> Result<Option<Lock>, &'static str> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)
        .map_err(|_| "Cannot open the installed package directory.")?;
    let try_lock = || {
        // SAFETY: the descriptor is open for the call.
        unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
    };
    if !try_lock() {
        let _ = writeln!(
            out,
            "Another ARC package change holds {}; waiting for it to finish (Ctrl-C cancels, and nothing is written).",
            root.display()
        );
        let _ = out.flush();
        while !try_lock() {
            if signal_pending() {
                return Ok(None);
            }
            std::thread::sleep(LOCK_RETRY);
        }
    }
    Ok(Some(Lock(file)))
}

/// Create the missing parents of `path`, remembering each one created.
fn make_parents(path: &Path, created: &mut Vec<PathBuf>) -> Result<(), &'static str> {
    let parent = path.parent().ok_or("Invalid package path.")?;
    let mut missing = Vec::new();
    let mut current = parent;
    while fs::symlink_metadata(current).is_err() {
        missing.push(current.to_path_buf());
        current = current.parent().ok_or("Invalid package path.")?;
    }
    for dir in missing.into_iter().rev() {
        fs::create_dir(&dir).map_err(|_| "Cannot create a package directory.")?;
        created.push(dir);
    }
    Ok(())
}

/// Publish `bytes` at `path` by rename, keeping an existing file's mode.
fn publish(path: &Path, bytes: &[u8]) -> Result<(), &'static str> {
    let parent = path.parent().ok_or("Invalid package path.")?;
    let id =
        arc_core::process_identity::random_job_id().map_err(|_| "Cannot name a temporary file.")?;
    let temporary = parent.join(format!("{TEMP_PREFIX}{id}.tmp"));
    let mode = fs::metadata(path).map_or(0o644, |m| m.permissions().mode() & 0o7777);
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_data()?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|_| "Cannot write a package file.")
}

/// Remove every empty directory below `root`, keeping `root`.
fn prune_below(root: &Path) {
    fn walk(dir: &Path) -> io::Result<()> {
        for entry in fs::read_dir(dir)?.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                let path = entry.path();
                let _ = walk(&path);
                let _ = fs::remove_dir(&path);
            }
        }
        Ok(())
    }
    let _ = walk(root);
}

/// Report one file the window has just written or deleted. The line goes
/// straight to the user's stderr, so a reader that stops reading (a paused
/// pager, or the VND-016 test's full pipe) holds the update here, inside the
/// window, with SIGINT and SIGTERM held pending until it resumes. A failed
/// report never fails the update.
fn progress(out: &mut dyn Write, verb: &str, path: &str) {
    let _ = writeln!(out, "  {verb}: {path}");
    let _ = out.flush();
}

/// Replace the installed package with `plan.next`.
pub(crate) fn apply(plan: &Plan<'_>, out: &mut dyn Write) -> Result<(), String> {
    apply_with(plan, out, &mut || {})
}

/// [`apply`], running `after_first` once right after the first file is
/// published inside the window (the in-window fault point of the tests).
pub(crate) fn apply_with(
    plan: &Plan<'_>,
    out: &mut dyn Write,
    after_first: &mut dyn FnMut(),
) -> Result<(), String> {
    let (written, removed) = plan.changes();
    let previous = plan.previous_map();
    let mut created = Vec::new();
    let mut journal = Journal::begin(TEMP_PREFIX);
    let mut held = None;
    let mut cancelled = false;
    let result = (|| {
        let Some(lock) = lock(plan.root, out)? else {
            // A pending signal: finish reports the cancellation.
            cancelled = true;
            return Ok(());
        };
        held = Some(lock);
        let current = super::super::install_core::read_package_dir(plan.root)
            .map_err(|_| "The installed package could not be read again.")?;
        if current != plan.previous {
            return Err("The installed package changed during the update.");
        }
        let mut first = true;
        for (path, bytes) in written {
            let target = plan.root.join(path);
            make_parents(&target, &mut created)?;
            let before = previous.get(path.as_str()).map(|bytes| bytes.to_vec());
            journal.publish(&target, before, bytes, || publish(&target, bytes))?;
            progress(out, "written", path);
            if std::mem::take(&mut first) {
                after_first();
            }
        }
        for (path, bytes) in removed {
            let target = plan.root.join(path);
            fs::remove_file(&target).map_err(|_| "Cannot remove an ARC package file.")?;
            journal.record(&target, Some(bytes.clone()), None)?;
            progress(out, "deleted", path);
        }
        Ok(())
    })();
    let finished = journal.finish(result);
    drop(held);
    match finished {
        Ok(()) if cancelled => Err("Update cancelled; nothing was written.".into()),
        Ok(()) => {
            prune_below(plan.root);
            Ok(())
        }
        Err(message) => {
            for dir in created.iter().rev() {
                let _ = fs::remove_dir(dir);
            }
            Err(message.to_owned())
        }
    }
}
