//! Durable staging locations and read-only legacy lookup.
use super::super::sys::{make_dir_at, sync, BoundDir};
use std::{
    ffi::{CStr, CString},
    io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

#[cfg(test)]
thread_local! {
    /// A test's private replacement for the per-user staging directories.
    pub(in super::super) static TEST_ANCHOR: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

pub(super) fn uid() -> libc::uid_t {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() }
}

fn private_anchors() -> Vec<PathBuf> {
    #[cfg(test)]
    if let Some(path) = TEST_ANCHOR.with(|anchor| anchor.borrow().clone()) {
        return vec![path];
    }
    arc_core::database_path()
        .ok()
        .and_then(|path| Some(path.parent()?.join("sweep-staging")))
        .into_iter()
        .chain(Some(PathBuf::from(format!(
            "/Users/Shared/arc-sweep-staging-{}",
            uid()
        ))))
        .collect()
}

fn persistent(path: &Path) -> bool {
    let logical = path.strip_prefix("/System/Volumes/Data").unwrap_or(path);
    let logical = logical.strip_prefix("/").unwrap_or(logical);
    !["private/tmp", "private/var/tmp", "private/var/folders"]
        .iter()
        .any(|entry| logical.starts_with(entry))
        && !logical
            .components()
            .any(|entry| matches!(entry.as_os_str().as_bytes(), b".Trash" | b".Trashes"))
        && !logical
            .ancestors()
            .any(|entry| entry.ends_with("Library/Caches"))
        && !std::env::temp_dir()
            .canonicalize()
            .is_ok_and(|temp| path.starts_with(temp))
}

fn resolved_parent(path: &Path) -> io::Result<PathBuf> {
    let parent = path
        .parent()
        .filter(|parent| parent.is_absolute())
        .ok_or(io::ErrorKind::InvalidInput)?;
    Ok(parent
        .canonicalize()?
        .join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?))
}

/// Bind the parent before creating a private anchor and persist its entry.
fn open_private(path: &Path, device: libc::dev_t) -> io::Result<BoundDir> {
    let parent = BoundDir::open(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    if parent.identity.st_dev != device {
        return Err(io::ErrorKind::CrossesDevices.into());
    }
    let name = CString::new(
        path.file_name()
            .ok_or(io::ErrorKind::InvalidInput)?
            .as_bytes(),
    )?;
    match make_dir_at(parent.raw(), &name) {
        Ok(()) => sync(parent.raw())?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let anchor = BoundDir::open(path)?;
    if !private(&anchor.identity, device) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(anchor)
}

pub(super) fn private(identity: &libc::stat, device: libc::dev_t) -> bool {
    identity.st_uid == uid() && identity.st_mode & 0o077 == 0 && identity.st_dev == device
}

/// Older deliveries used this location. It is for read-only recovery.
#[cfg(target_os = "macos")]
pub(in super::super) fn legacy_user_anchor() -> Option<PathBuf> {
    let mut bytes = [0_u8; libc::PATH_MAX as usize];
    // SAFETY: confstr writes at most the buffer's capacity.
    let size = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_DIR,
            bytes.as_mut_ptr().cast(),
            bytes.len(),
        )
    };
    if size == 0 || size > bytes.len() {
        return None;
    }
    let path = CStr::from_bytes_until_nul(&bytes).ok()?;
    let path = Path::new(std::ffi::OsStr::from_bytes(path.to_bytes()));
    let path = path.strip_prefix("/var").map_or_else(
        |_| path.to_path_buf(),
        |suffix| Path::new("/private/var").join(suffix),
    );
    // Keep the path when access fails, so recovery can report an
    // unverified anchor instead of ruling out retained data.
    Some(path.canonicalize().unwrap_or(path))
}

#[cfg(not(target_os = "macos"))]
pub(in super::super) fn legacy_user_anchor() -> Option<PathBuf> {
    None
}

/// The top directory of the volume holding `root`.
fn volume_root(root: &Path) -> Option<PathBuf> {
    let device = std::fs::symlink_metadata(root).ok()?.dev();
    let mut top = root;
    while let Some(parent) = top.parent() {
        if std::fs::symlink_metadata(parent).ok()?.dev() != device {
            break;
        }
        top = parent;
    }
    Some(top.to_path_buf())
}

/// Include all staging locations used by earlier releases, without creating
/// directories or reconciling their contents.
pub(super) fn recovery_anchors(root: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    private_anchors()
        .into_iter()
        .chain(Some(PathBuf::from(format!(
            "/private/tmp/arc-sweep-staging-{}",
            uid()
        ))))
        .filter_map(|path| match resolved_parent(&path) {
            Ok(resolved) => Some(resolved),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => Some(path),
        })
        .chain(root.parent().map(Path::to_path_buf))
        .chain(legacy_user_anchor())
        .chain(volume_root(root))
        .filter(move |path| !path.starts_with(root))
}

/// No directory shared by `root` and `anchor` can be renamed by this user,
/// so no rename moves the payload together with the source tree.
pub(in super::super) fn fixed_relative_to(root: &Path, anchor: &Path) -> bool {
    let shared: PathBuf = root
        .components()
        .zip(anchor.components())
        .take_while(|(left, right)| left == right)
        .map(|(part, _)| part)
        .collect();
    let user = uid();
    shared.ancestors().all(|dir| {
        let Some(parent) = dir.parent() else {
            return true;
        };
        let (Ok(meta), Ok(above)) = (
            std::fs::symlink_metadata(dir),
            std::fs::symlink_metadata(parent),
        ) else {
            return false;
        };
        if !meta.is_dir() {
            return false;
        }
        if meta.dev() != above.dev() {
            // A mount point stays where it is mounted.
            return true;
        }
        if above.uid() == user {
            return false;
        }
        let Ok(path) = CString::new(std::os::unix::ffi::OsStrExt::as_bytes(parent.as_os_str()))
        else {
            return false;
        };
        // SAFETY: path is NUL terminated; faccessat only reads it.
        let writable =
            unsafe { libc::faccessat(libc::AT_FDCWD, path.as_ptr(), libc::W_OK, libc::AT_EACCESS) }
                == 0;
        // A sticky parent lets only the owners rename the entry.
        !writable || (above.mode() & libc::S_ISVTX as u32 != 0 && meta.uid() != user)
    })
}

pub(super) fn stage_anchors(root: &BoundDir) -> impl Iterator<Item = io::Result<BoundDir>> + '_ {
    let mut candidates: Vec<_> = private_anchors()
        .into_iter()
        .filter_map(|path| resolved_parent(&path).ok())
        .map(|path| (path, true))
        .collect();
    #[cfg(test)]
    let override_set = TEST_ANCHOR.with(|anchor| anchor.borrow().is_some());
    #[cfg(not(test))]
    let override_set = false;
    if !override_set {
        candidates.extend(volume_root(&root.path).map(|path| (path, false)));
    }
    candidates
        .into_iter()
        .filter(|(path, _)| {
            !path.starts_with(&root.path) && persistent(path) && fixed_relative_to(&root.path, path)
        })
        .map(|(path, private)| {
            if private {
                open_private(&path, root.identity.st_dev)
            } else {
                BoundDir::open(&path)
            }
        })
}
