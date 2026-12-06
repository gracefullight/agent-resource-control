//! The bounded, rotated diagnostics files (`diagnostics.local`, Phase 4
//! closeout Lane C): `local.jsonl` is the current file and `local.1.jsonl`
//! .. `local.<ROTATED_FILES>.jsonl` the older ones. Before an entry would
//! take the current file past its bound, the files shift by one (the oldest
//! is dropped) and the entry starts a new current file, so no file exceeds
//! the bound and the log never holds more than `ROTATED_FILES + 1` files.
//! The directory is owner-only (0700) and every file 0600. Appends are
//! serialized within the daemon process.
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
};

/// The default per-file bound.
pub(crate) const DEFAULT_FILE_BYTES: u64 = 256 * 1024;
/// The smallest per-file bound the explicit configuration accepts.
pub(crate) const MIN_FILE_BYTES: u64 = 2048;
/// The largest single entry, newline included (never above [`MIN_FILE_BYTES`]).
pub(crate) const MAX_ENTRY_BYTES: usize = 2048;
/// Older files kept beside the current one.
pub(crate) const ROTATED_FILES: usize = 2;
/// The current file's name.
pub(crate) const CURRENT: &str = "local.jsonl";

static APPEND: Mutex<()> = Mutex::new(());

/// The path of file `index` (0 = current) in `directory`.
pub(crate) fn file(directory: &Path, index: usize) -> PathBuf {
    match index {
        0 => directory.join(CURRENT),
        n => directory.join(format!("local.{n}.jsonl")),
    }
}

/// Append one complete `line`, rotating first when it would not fit.
pub(crate) fn append(directory: &Path, line: &[u8], max_file_bytes: u64) -> io::Result<()> {
    if line.is_empty() || line.len() > MAX_ENTRY_BYTES || line.len() as u64 > max_file_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "entry out of bounds",
        ));
    }
    let _guard = APPEND
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    let current = file(directory, 0);
    let size = match fs::symlink_metadata(&current) {
        Ok(metadata) if metadata.is_file() => metadata.len(),
        Ok(_) => {
            return Err(io::Error::other(
                "the diagnostics log is not a regular file",
            ))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
        Err(error) => return Err(error),
    };
    if size > 0 && size + line.len() as u64 > max_file_bytes {
        rotate(directory)?;
    }
    let mut out = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&current)?;
    out.set_permissions(fs::Permissions::from_mode(0o600))?;
    out.write_all(line)
}

fn rotate(directory: &Path) -> io::Result<()> {
    match fs::remove_file(file(directory, ROTATED_FILES)) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    for index in (0..ROTATED_FILES).rev() {
        match fs::rename(file(directory, index), file(directory, index + 1)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn rotation_bounds_every_file_and_the_file_count() {
        let root = std::env::temp_dir().join(format!(
            "arc-diagnostics-rotate-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _cleanup = Dir(root.clone());
        let directory = root.join("diagnostics");
        let max = MIN_FILE_BYTES;
        for index in 0..100 {
            let line = format!("{{\"n\":{index},\"pad\":\"{}\"}}\n", "x".repeat(180));
            append(&directory, line.as_bytes(), max).unwrap();
        }
        let mut names: Vec<String> = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["local.1.jsonl", "local.2.jsonl", "local.jsonl"]);
        for index in 0..=ROTATED_FILES {
            let path = file(&directory, index);
            let metadata = fs::metadata(&path).unwrap();
            assert!(
                metadata.len() <= max,
                "{}: {}",
                path.display(),
                metadata.len()
            );
            assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
            for line in fs::read_to_string(&path).unwrap().lines() {
                serde_json::from_str::<serde_json::Value>(line).unwrap();
            }
        }
        // The newest entry is last in the current file; the oldest were dropped.
        let current = fs::read_to_string(file(&directory, 0)).unwrap();
        assert!(current.lines().last().unwrap().contains("\"n\":99"));
        let oldest = fs::read_to_string(file(&directory, ROTATED_FILES)).unwrap();
        assert!(!oldest.contains("\"n\":0,"));
        assert_eq!(
            fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(append(&directory, &vec![b'x'; MAX_ENTRY_BYTES + 1], max).is_err());
    }
}
