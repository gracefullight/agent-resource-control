//! Bounded, read-only lookups: executables on the explicit PATH, documented
//! files and directories, and npm package manifests. Nothing here writes,
//! follows a FIFO or reads more than [`MAX_FILE_BYTES`] of one file.
use super::vendors::Entry;
use arc_ipc::plugins::{UnavailableReason, MAX_PROJECT_ROOT_BYTES};
use std::{
    ffi::OsStr,
    fs,
    io::Read,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

/// Largest documented file or manifest read.
pub(super) const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// PATH entries examined; later entries are ignored.
const MAX_PATH_ENTRIES: usize = 64;
/// Directory entries examined for one `dir/*.ext` location.
const MAX_DIRECTORY_ENTRIES: usize = 256;
/// Matching files parsed for one `dir/*.ext` location.
const MAX_GLOB_FILES: usize = 32;
/// Ancestors searched above an executable for its npm package manifest.
const MAX_MANIFEST_DEPTH: usize = 8;

/// An absolute location with its wire text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Located {
    pub(super) path: PathBuf,
    pub(super) text: String,
}

impl Located {
    fn new(path: PathBuf) -> Option<Self> {
        let text = path.to_str()?.to_owned();
        (path.is_absolute() && text.len() <= MAX_PROJECT_ROOT_BYTES && !text.contains('\0'))
            .then_some(Self { path, text })
    }
}

/// The first executable of `names` on `path` under HOME (`user`) and the
/// first outside HOME (`outside`), in PATH order. Relative PATH entries are
/// ignored.
#[derive(Debug, Default)]
pub(super) struct Executables {
    pub(super) user: Option<Located>,
    pub(super) outside: Option<Located>,
}

pub(super) fn executables(
    names: &[&str],
    path: Option<&OsStr>,
    home: Option<&Path>,
) -> Executables {
    let mut found = Executables::default();
    let Some(path) = path else { return found };
    for directory in std::env::split_paths(path).take(MAX_PATH_ENTRIES) {
        if !directory.is_absolute() {
            continue;
        }
        for name in names {
            let candidate = directory.join(name);
            let executable = fs::metadata(&candidate)
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0);
            let Some(located) = executable.then(|| Located::new(candidate)).flatten() else {
                continue;
            };
            let slot = if home.is_some_and(|home| located.path.starts_with(home)) {
                &mut found.user
            } else {
                &mut found.outside
            };
            if slot.is_none() {
                *slot = Some(located);
            }
        }
        if found.user.is_some() && found.outside.is_some() {
            break;
        }
    }
    found
}

/// What the documented locations of one scope hold.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Files {
    Absent,
    /// The first documented location that exists.
    Present(Located),
    /// A documented location exists but could not be read or parsed.
    Unreadable,
}

pub(super) fn files(base: &Path, entries: &[Entry]) -> Files {
    let mut first = None;
    for entry in entries {
        let outcome = match *entry {
            Entry::File(relative) => file(&base.join(relative)),
            Entry::Dir(relative) => directory(&base.join(relative)),
            Entry::Glob(relative, extension) => glob(&base.join(relative), extension),
        };
        match outcome {
            Files::Absent => {}
            Files::Unreadable => return Files::Unreadable,
            Files::Present(located) => {
                first.get_or_insert(located);
            }
        }
    }
    first.map_or(Files::Absent, Files::Present)
}

fn file(path: &Path) -> Files {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Files::Absent,
        Err(_) => return Files::Unreadable,
        Ok(_) => {}
    }
    match (read(path), Located::new(path.to_path_buf())) {
        (Ok(bytes), Some(located)) if well_formed(path, &bytes) => Files::Present(located),
        _ => Files::Unreadable,
    }
}

fn directory(path: &Path) -> Files {
    match fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Files::Absent,
        Ok(meta) if meta.is_dir() => {
            Located::new(path.to_path_buf()).map_or(Files::Unreadable, Files::Present)
        }
        _ => Files::Unreadable,
    }
}

fn glob(path: &Path, extension: &str) -> Files {
    let entries = match fs::read_dir(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Files::Absent,
        Err(_) => return Files::Unreadable,
        Ok(entries) => entries,
    };
    let mut matching: Vec<PathBuf> = entries
        .take(MAX_DIRECTORY_ENTRIES)
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == extension))
        .collect();
    matching.sort();
    let mut first = None;
    for candidate in matching.into_iter().take(MAX_GLOB_FILES) {
        match file(&candidate) {
            Files::Absent => {}
            Files::Unreadable => return Files::Unreadable,
            Files::Present(located) => {
                first.get_or_insert(located);
            }
        }
    }
    first.map_or(Files::Absent, Files::Present)
}

/// A regular file of at most [`MAX_FILE_BYTES`], opened without blocking.
fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

/// `.json` must parse; any other documented file must be UTF-8 text.
fn well_formed(path: &Path, bytes: &[u8]) -> bool {
    if path.extension().is_some_and(|ext| ext == "json") {
        serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
    } else {
        std::str::from_utf8(bytes).is_ok()
    }
}

/// The `version` of npm package `package` installed beside `executable`:
/// the manifest above the executable's resolved target, or
/// `<bin>/../lib/node_modules/<package>/package.json`. A missing, unreadable
/// or malformed manifest, or one without a version, is `unreadable_manifest`.
pub(super) fn npm_version(executable: &Path, package: &str) -> Result<String, UnavailableReason> {
    let mut candidates = Vec::new();
    if let Ok(target) = fs::canonicalize(executable) {
        candidates.extend(
            target
                .ancestors()
                .skip(1)
                .take(MAX_MANIFEST_DEPTH)
                .map(|dir| dir.join("package.json")),
        );
    }
    if let Some(prefix) = executable.parent().and_then(Path::parent) {
        candidates.push(
            prefix
                .join("lib/node_modules")
                .join(package)
                .join("package.json"),
        );
    }
    for candidate in candidates {
        if !fs::symlink_metadata(&candidate).is_ok_and(|_| candidate.is_file()) {
            continue;
        }
        let Ok(bytes) = read(&candidate) else {
            return Err(UnavailableReason::UnreadableManifest);
        };
        let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            return Err(UnavailableReason::UnreadableManifest);
        };
        if manifest["name"].as_str() != Some(package) {
            continue;
        }
        return manifest["version"]
            .as_str()
            .and_then(super::version::token)
            .ok_or(UnavailableReason::UnreadableManifest);
    }
    Err(UnavailableReason::UnreadableManifest)
}
