//! File operations of the package install core: reading a `--package`
//! tree, publishing by rename, and pruning ARC's directories.
use super::{PackageFile, Scope, TEMP_PREFIX};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};

/// A package path: relative, `/`-separated, only normal components.
pub(super) fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// Every regular file below `dir`, in path order; a symlink, a special
/// file or an unreadable entry refuses the directory.
pub(crate) fn read_package_dir(dir: &Path) -> Result<Vec<PackageFile>, String> {
    let shown = dir.display();
    match fs::symlink_metadata(dir) {
        Ok(metadata) if metadata.is_dir() => {}
        _ => {
            return Err(format!(
                "--package {shown} is not a directory. Nothing was written."
            ))
        }
    }
    let mut files = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let entries = fs::read_dir(dir.join(&relative))
            .map_err(|error| format!("Cannot read {shown}: {error}. Nothing was written."))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("Cannot read {shown}: {error}."))?;
            let path = relative.join(entry.file_name());
            let kind = entry
                .file_type()
                .map_err(|e| format!("Cannot read {shown}: {e}."))?;
            let text = path
                .to_str()
                .map(str::to_owned)
                .filter(|t| safe_relative(t));
            match (text, kind.is_dir(), kind.is_file()) {
                (Some(_), true, _) => pending.push(path),
                (Some(text), _, true) => {
                    let bytes = fs::read(dir.join(&path))
                        .map_err(|e| format!("Cannot read {}: {e}.", path.display()))?;
                    files.push((text, bytes));
                }
                _ => {
                    return Err(format!(
                        "--package {shown} holds {}, which is not a regular file or directory. Nothing was written.",
                        path.display()
                    ))
                }
            }
        }
    }
    files.sort();
    Ok(files)
}

pub(super) fn read_state(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Create the missing parents of `path`, remembering each one created.
pub(super) fn make_parents(path: &Path, created: &mut Vec<PathBuf>) -> Result<(), &'static str> {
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
pub(super) fn publish(path: &Path, bytes: &[u8]) -> Result<(), &'static str> {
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

/// The directory pruning never reaches: the workspace, or HOME.
pub(super) fn scope_base(scope: Scope, workspace: Option<&Path>) -> Option<PathBuf> {
    match scope {
        Scope::Workspace => workspace.map(Path::to_path_buf),
        Scope::User => std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute()),
    }
}

/// Remove each empty ancestor of `path` strictly inside `base`.
pub(super) fn prune_ancestors(path: &Path, base: &Path) {
    let mut current = path.parent();
    while let Some(dir) = current.filter(|dir| dir.starts_with(base) && *dir != base) {
        if fs::remove_dir(dir).is_err() {
            break;
        }
        current = dir.parent();
    }
}

/// Remove `root` and every now-empty directory below it.
pub(super) fn prune(root: &Path) {
    fn walk(dir: &Path) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    walk(&entry.path());
                }
            }
        }
        let _ = fs::remove_dir(dir);
    }
    walk(root);
}
