//! Where a conversation record is, without storing its name (SRS 12.8;
//! AT-TRF-09, VND-009: no raw session id is stored).
//!
//! Claude Code names its transcript after the raw session id, so the CLI
//! recognizer claims a record only by its identity path,
//! `/.vol/<device>/<inode>` (the macOS volfs path that addresses a file by
//! `device:inode`), and that is all `resource_objects` keeps. Stat and
//! unlink go through the identity path, so they always reach the claimed
//! file even if it was renamed. The record's current path is read only in
//! memory ([`resolve`], `fcntl(F_GETPATH)` on a descriptor opened through
//! the identity path and checked to be that file), for the format rules
//! (extension, enclosing database) and the open-file and working-directory
//! checks, which compare against the paths the kernel reports. It is never
//! stored, logged or sent; the display path keeps only its directory.
//! APFS never reuses an inode number on a volume (HFS+ only after its
//! 32-bit catalog ids wrap), so an identity path cannot come to name
//! another record.
use crate::sweep::project::identity::Node;
use std::{
    ffi::CStr,
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
};

/// The identity path of `device:inode`.
pub(super) fn identity_path(device: u64, inode: u64) -> String {
    format!("/.vol/{device}/{inode}")
}

/// True when `node` is addressed by its own identity path.
pub(super) fn addressed(node: &Node) -> bool {
    node.path == identity_path(node.device, node.inode)
}

/// The current path of the regular file `node` names, read in memory only;
/// `None` when it is gone, is not that file or cannot be read.
pub(super) fn resolve(node: &Node) -> Option<PathBuf> {
    if !addressed(node) {
        return None;
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&node.path)
        .ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.file_type().is_file()
        || (metadata.dev(), metadata.ino()) != (node.device, node.inode)
    {
        return None;
    }
    let mut buffer = [0u8; libc::PATH_MAX as usize];
    // SAFETY: the descriptor is open for the call and F_GETPATH writes at
    // most PATH_MAX bytes, NUL-terminated, into the buffer.
    let written = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, buffer.as_mut_ptr()) };
    if written == -1 {
        return None;
    }
    let path = Path::new(std::ffi::OsStr::from_bytes(
        CStr::from_bytes_until_nul(&buffer).ok()?.to_bytes(),
    ))
    .to_path_buf();
    // The path read must still be the same file.
    let named = fs::symlink_metadata(&path).ok()?;
    ((named.dev(), named.ino()) == (node.device, node.inode) && path.is_absolute()).then_some(path)
}

/// The display path of a record: its directory (masked), never its name.
pub(super) fn display(node: &Node, current: Option<&Path>) -> String {
    let directory = current
        .and_then(Path::parent)
        .and_then(Path::to_str)
        .map(|dir| crate::sweep::project::label(dir, crate::sweep::project::home().as_deref()));
    match directory {
        Some(dir) => format!("{dir}/… (inode {})", node.inode),
        None => format!("… (inode {})", node.inode),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_is_reached_by_identity_and_its_name_stays_in_memory() {
        let dir = std::env::temp_dir().join(format!("arc-conv-locate-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dir = fs::canonicalize(&dir).unwrap();
        let session = "3acb5359-ba96-4012-935e-ec726553d47c";
        let file = dir.join(format!("{session}.jsonl"));
        fs::write(&file, b"{}\n").unwrap();
        let m = fs::metadata(&file).unwrap();
        let node = Node {
            path: identity_path(m.dev(), m.ino()),
            device: m.dev(),
            inode: m.ino(),
        };
        assert_eq!(resolve(&node), Some(file.clone()));
        let shown = display(&node, Some(&file));
        assert!(
            shown.ends_with(&format!("/… (inode {})", m.ino())),
            "{shown}"
        );
        assert!(!shown.contains(session), "{shown}");
        // A renamed record is still the same file; its new name is read.
        let renamed = dir.join("renamed.jsonl");
        fs::rename(&file, &renamed).unwrap();
        assert_eq!(resolve(&node), Some(renamed.clone()));
        // A node not addressed by its own identity is never resolved.
        let named = Node {
            path: renamed.to_str().unwrap().into(),
            ..node.clone()
        };
        assert!(!addressed(&named));
        assert_eq!(resolve(&named), None);
        fs::remove_file(&renamed).unwrap();
        assert_eq!(resolve(&node), None);
        assert_eq!(display(&node, None), format!("… (inode {})", m.ino()));
        let _ = fs::remove_dir_all(&dir);
    }
}
