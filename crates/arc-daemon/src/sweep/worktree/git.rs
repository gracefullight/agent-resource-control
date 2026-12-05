//! Bounded children of the explicitly configured `git` (`ARC_GIT_PATH`, an
//! absolute path to an executable file): `worktree list --porcelain -z`,
//! `status --porcelain -z` (counts only) and the one
//! `worktree remove --force <path>`. Each child runs with a cleared
//! environment (PATH and HOME only, no prompt, no optional locks so a read
//! never rewrites the index), no stdin, and is killed at its deadline.
use std::{
    ffi::OsStr,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) const GIT_PATH_ENV: &str = "ARC_GIT_PATH";
pub(super) const NOT_CONFIGURED: &str = "git not configured";
const POLL: Duration = Duration::from_millis(5);
const MAX_OUTPUT: u64 = 16 << 20;

/// The configured `git` executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Git(PathBuf);

/// One record of `git worktree list --porcelain -z`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) path: PathBuf,
    /// The first record: the repository's main worktree (or bare repository).
    pub(super) main: bool,
    pub(super) locked: bool,
    pub(super) prunable: bool,
}

/// Parse the `-z` porcelain: NUL-terminated fields, a record per
/// `worktree <path>` field, the first record being the main worktree.
pub(super) fn parse_list(bytes: &[u8]) -> Vec<Entry> {
    use std::os::unix::ffi::OsStrExt;
    let mut entries: Vec<Entry> = Vec::new();
    for field in bytes.split(|b| *b == 0) {
        if let Some(path) = field.strip_prefix(b"worktree ") {
            entries.push(Entry {
                path: PathBuf::from(OsStr::from_bytes(path)),
                main: entries.is_empty(),
                ..Entry::default()
            });
        } else if let Some(entry) = entries.last_mut() {
            let word = field.split(|b| *b == b' ').next().unwrap_or_default();
            match word {
                b"locked" => entry.locked = true,
                b"prunable" => entry.prunable = true,
                _ => {}
            }
        }
    }
    entries
}

/// `(uncommitted, untracked)` entries of `git status --porcelain=v1 -z`; a
/// rename or copy carries its source as one more field.
pub(super) fn parse_status(bytes: &[u8]) -> (u64, u64) {
    let (mut uncommitted, mut untracked) = (0, 0);
    let mut fields = bytes.split(|b| *b == 0).filter(|f| !f.is_empty());
    while let Some(field) = fields.next() {
        match field.get(..2) {
            Some(b"??") => untracked += 1,
            Some(b"!!") | None => {}
            Some(code) => {
                uncommitted += 1;
                if code.contains(&b'R') || code.contains(&b'C') {
                    fields.next();
                }
            }
        }
    }
    (uncommitted, untracked)
}

impl Git {
    /// `ARC_GIT_PATH`, when it names an absolute executable file.
    pub(super) fn from_env() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os(GIT_PATH_ENV)?);
        (path.is_absolute() && path.is_file()).then_some(Self(path))
    }

    /// `git -C <dir> <args>`; stdout on exit status 0.
    fn run(&self, dir: &Path, args: &[&OsStr], deadline: Instant) -> Result<Vec<u8>, &'static str> {
        let mut command = Command::new(&self.0);
        command.env_clear();
        for name in ["PATH", "HOME"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn().map_err(|_| "GIT_UNAVAILABLE")?;
        let stdout = child.stdout.take().ok_or("GIT_UNAVAILABLE")?;
        let reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            stdout
                .take(MAX_OUTPUT)
                .read_to_end(&mut bytes)
                .map(|_| bytes)
        });
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return Err("GIT_TIMEOUT");
                }
            }
        };
        let output = reader
            .join()
            .map_err(|_| "GIT_FAILED")?
            .map_err(|_| "GIT_FAILED")?;
        if status.success() {
            Ok(output)
        } else {
            Err("GIT_FAILED")
        }
    }

    /// The worktrees of the repository `dir` belongs to.
    pub(super) fn list(&self, dir: &Path, deadline: Instant) -> Result<Vec<Entry>, &'static str> {
        let args = ["worktree", "list", "--porcelain", "-z"].map(OsStr::new);
        self.run(dir, &args, deadline)
            .map(|bytes| parse_list(&bytes))
    }

    /// Uncommitted and untracked counts; recorded only, never a reason to keep.
    pub(super) fn dirty(&self, worktree: &Path, deadline: Instant) -> Option<(u64, u64)> {
        let args = [
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=all",
        ]
        .map(OsStr::new);
        self.run(worktree, &args, deadline)
            .ok()
            .map(|bytes| parse_status(&bytes))
    }

    /// One `git worktree remove --force <path>` from the main worktree. A
    /// single `--force` removes a dirty worktree and refuses a locked one;
    /// it is never repeated.
    pub(super) fn remove(
        &self,
        main: &Path,
        worktree: &Path,
        deadline: Instant,
    ) -> Result<(), &'static str> {
        let args = [
            OsStr::new("worktree"),
            OsStr::new("remove"),
            OsStr::new("--force"),
            worktree.as_os_str(),
        ];
        self.run(main, &args, deadline).map(|_| ())
    }
}
