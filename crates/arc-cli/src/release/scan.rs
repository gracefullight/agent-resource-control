//! The files of a release directory: regular files only, `/`-separated
//! relative paths in order, each hashed with the VND-016 SHA-256 helper.
//! A symlink or special file is refused by name; the manifest and its
//! detached signature are skipped when they sit inside the directory.
use super::{
    model::refuse,
    verify_api::{RefusalReason, ReleaseRefusal},
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

/// A release file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OnDisk {
    pub(crate) size: u64,
}

/// The absolute, normalised form of `path` for skip comparisons.
fn normal(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| std::path::absolute(path).unwrap_or_default())
}

/// Every regular file below `dir`, except `skip` (compared by their
/// canonical paths), keyed by relative path.
pub(crate) fn files(
    dir: &Path,
    skip: &[&Path],
) -> Result<BTreeMap<String, OnDisk>, ReleaseRefusal> {
    let shown = dir.display().to_string();
    match fs::symlink_metadata(dir) {
        Ok(metadata) if metadata.is_dir() => {}
        _ => {
            return Err(refuse(
                RefusalReason::Missing,
                shown.clone(),
                format!("{shown} is not a release directory; pass the directory that holds bin/, desktop/ and adapters/."),
            ))
        }
    }
    let skip: Vec<PathBuf> = skip.iter().map(|path| normal(path)).collect();
    let root = normal(dir);
    let mut found = BTreeMap::new();
    let mut pending = vec![String::new()];
    let unreadable = |path: &str, error: io::Error| {
        refuse(
            RefusalReason::Missing,
            path,
            format!("{path} cannot be read ({error}); fix its permissions and retry."),
        )
    };
    while let Some(relative) = pending.pop() {
        let entries = fs::read_dir(root.join(&relative)).map_err(|e| unreadable(&relative, e))?;
        for entry in entries {
            let entry = entry.map_err(|e| unreadable(&relative, e))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(refuse(
                    RefusalReason::Extra,
                    format!("{relative}/{}", name.to_string_lossy()),
                    "A release file name must be UTF-8.",
                ));
            };
            let path = if relative.is_empty() {
                name.to_owned()
            } else {
                format!("{relative}/{name}")
            };
            let kind = entry.file_type().map_err(|e| unreadable(&path, e))?;
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                if skip.contains(&root.join(&path)) {
                    continue;
                }
                let size = entry.metadata().map_err(|e| unreadable(&path, e))?.len();
                found.insert(path, OnDisk { size });
            } else {
                return Err(refuse(
                    RefusalReason::Extra,
                    path.clone(),
                    format!(
                        "{path} is a symlink or special file; a release holds regular files only."
                    ),
                ));
            }
        }
    }
    Ok(found)
}

/// The lower-case hex SHA-256 of the file at `path`, through the VND-016
/// digest helper.
pub(crate) fn digest(path: &Path) -> io::Result<String> {
    Ok(crate::plugins::release_seam::sha256(&fs::read(path)?))
}

/// A small metadata file, at most `limit` bytes.
pub(crate) fn read_bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("not a regular file of at most {limit} bytes"),
        ));
    }
    fs::read(path)
}
