//! File operations of `arcctl setup`: owner-only atomic writes, the copy of
//! a binary or bundle into the prefix, and removals that never follow a
//! symlink out of an ARC-owned path.
use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::Path,
};

/// Create `dir` and its missing ancestors owner-only (0700).
pub(super) fn make_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// Write `bytes` to `path` through a sibling temporary file and a rename,
/// with `mode`.
pub(super) fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent directory"))?;
    make_dir(parent)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let temporary = parent.join(format!(".{name}.arc-{}", std::process::id()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&temporary)?;
        io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(mode))?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Copy the regular file `from` to `to` (0755), replacing an earlier copy.
pub(super) fn copy_executable(from: &Path, to: &Path) -> io::Result<()> {
    let bytes = fs::read(from)?;
    write_atomic(to, &bytes, 0o755)
}

/// Copy the directory tree `from` into `to`, replacing an earlier copy.
/// Symlinks are refused: a bundle is copied byte for byte, never followed.
pub(super) fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    remove_tree(to)?;
    copy_dir(from, to)
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    make_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is a symlink", entry.path().display()),
            ));
        } else if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            let mode = entry.metadata()?.permissions().mode() & 0o777;
            write_atomic(&target, &fs::read(entry.path())?, mode | 0o600)?;
        }
    }
    Ok(())
}

/// Remove `path` (a file, a symlink itself, or a directory tree without
/// following symlinks). Returns whether anything was removed.
pub(super) fn remove_tree(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path).map(|()| true),
        Ok(_) => fs::remove_file(path).map(|()| true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Remove the file `path` when present. Returns whether it was removed.
pub(super) fn remove_file(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Remove `dir` only when it is an empty directory.
pub(super) fn remove_empty_dir(dir: &Path) {
    let _ = fs::remove_dir(dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_replace_earlier_ones_and_removal_never_follows_a_symlink() {
        let root = std::env::temp_dir().join(format!("arc-setup-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bundle = root.join("ARC.app");
        fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        fs::write(bundle.join("Contents/Info.plist"), b"info").unwrap();
        fs::write(bundle.join("Contents/MacOS/arc-desktop"), b"bin").unwrap();
        let prefix = root.join("prefix");
        copy_tree(&bundle, &prefix.join("ARC.app")).unwrap();
        fs::write(bundle.join("Contents/Info.plist"), b"info2").unwrap();
        copy_tree(&bundle, &prefix.join("ARC.app")).unwrap();
        assert_eq!(
            fs::read(prefix.join("ARC.app/Contents/Info.plist")).unwrap(),
            b"info2"
        );
        let outside = root.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep"), b"keep").unwrap();
        std::os::unix::fs::symlink(&outside, prefix.join("link")).unwrap();
        std::os::unix::fs::symlink(&outside, bundle.join("link")).unwrap();
        assert!(copy_tree(&bundle, &root.join("refused")).is_err());
        assert!(remove_tree(&prefix).unwrap());
        assert!(!remove_tree(&prefix).unwrap());
        assert_eq!(fs::read(outside.join("keep")).unwrap(), b"keep");
        copy_executable(&outside.join("keep"), &root.join("bin/arcctl")).unwrap();
        let mode = fs::metadata(root.join("bin/arcctl"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o755);
        assert!(remove_file(&root.join("bin/arcctl")).unwrap());
        assert!(!remove_file(&root.join("bin/arcctl")).unwrap());
        remove_empty_dir(&root.join("bin"));
        assert!(!root.join("bin").exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
