//! Project-file capture for build-graph recognizers (DET-010 seam, SRS §8.4).
//!
//! For `make`, `just` and `task`, the file the tool selects in the invocation
//! directory (`ProjectFileKind::names`, first present) is read through the
//! bounded metadata reader (`fresh.rs`: no symlink, no FIFO, size-capped,
//! identity checked around the read) and kept in the project analysis cache
//! (`store.rs`) as a version-6 entry: the file's relative name, stat
//! identity (device, inode, size, mtime, ctime) and SHA-256 digest, plus the
//! higher-precedence names found absent. A reuse reads the file again and
//! compares its digest (equal bytes refresh a changed identity), and requires
//! every recorded absent name to stay absent; anything else is a miss. The
//! bytes reach the detector registry only as transient `ProjectFile` data;
//! the entry holds no contents. The selection is checked again at the
//! decision boundary. Nothing is executed and no other file is read.
use super::project::{fresh, store};
use arc_detector::{
    scripts::{
        cache::{
            CachedFile, Entry, Outcome, ProjectFile, ProjectFileKind, ENTRY_VERSION,
            MAX_PROJECT_FILE_BYTES,
        },
        MetadataStats,
    },
    Classification,
};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// The captured files of one invocation and how the cache answered.
#[derive(Debug)]
pub(crate) struct Captured {
    pub(crate) files: Vec<ProjectFile>,
    pub(crate) cache: Outcome,
    /// The validated selection, rechecked at the decision boundary.
    selection: Option<(PathBuf, Entry)>,
}

/// The project-file kind `argv`'s program reads, if any. Pure syntax.
pub(crate) fn kind(argv: &[OsString]) -> Option<ProjectFileKind> {
    ProjectFileKind::of_program(argv.first()?.to_str()?)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The entry name: a domain separate from workspace entries of the same root.
fn key(dir: &Path, kind: ProjectFileKind) -> String {
    let mut hash = Sha256::new();
    for part in [
        &b"arc.project-files.v1"[..],
        dir.as_os_str().as_bytes(),
        format!("{kind:?}").as_bytes(),
    ] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    hex(&hash.finalize())
}

/// Read and select the file for `kind` in `cwd` through the user cache.
pub(crate) fn capture(kind: ProjectFileKind, cwd: &Path) -> Captured {
    capture_in(store::Store::open(), kind, cwd)
}

pub(crate) fn capture_in(
    store: Option<store::Store>,
    kind: ProjectFileKind,
    cwd: &Path,
) -> Captured {
    let none = |cache| Captured {
        files: Vec::new(),
        cache,
        selection: None,
    };
    let Ok(dir) = cwd.canonicalize() else {
        return none(Outcome::None);
    };
    let key = key(&dir, kind);
    let miss = if store.is_some() {
        Outcome::Miss
    } else {
        Outcome::None
    };
    if let Some(store) = &store {
        if let Some(mut entry) = store.load(&key) {
            if let Some((file, refreshed)) = validate(&mut entry, &dir, kind) {
                if refreshed {
                    store.save(&key, &entry);
                }
                return Captured {
                    files: vec![file],
                    cache: Outcome::Hit,
                    selection: Some((dir, entry)),
                };
            }
        }
    }
    let mut budget = MetadataStats::default();
    let mut absent = Vec::new();
    for name in kind.names() {
        match fresh::read(&dir.join(name), &mut budget) {
            Ok(None) => absent.push(name.to_owned()),
            Ok(Some((bytes, identity))) => {
                let Some(contents) = text(bytes.clone()) else {
                    return none(miss);
                };
                let entry = Entry {
                    version: ENTRY_VERSION,
                    files: vec![CachedFile {
                        path: name.to_owned(),
                        identity,
                        sha256: hex(&Sha256::digest(&bytes)),
                    }],
                    memberships: Vec::new(),
                    absent,
                    results: Vec::new(),
                };
                if let Some(store) = &store {
                    store.save(&key, &entry);
                }
                return Captured {
                    files: vec![ProjectFile {
                        kind,
                        name: name.to_owned(),
                        contents,
                    }],
                    cache: miss,
                    selection: Some((dir, entry)),
                };
            }
            Err(_) => return none(miss),
        }
    }
    none(miss)
}

fn text(bytes: Vec<u8>) -> Option<String> {
    (bytes.len() <= MAX_PROJECT_FILE_BYTES)
        .then(|| String::from_utf8(bytes).ok())
        .flatten()
}

/// The file of a well-formed entry when its digest and the recorded absent
/// names still hold; equal bytes under a new identity refresh it.
fn validate(entry: &mut Entry, dir: &Path, kind: ProjectFileKind) -> Option<(ProjectFile, bool)> {
    let [file] = entry.files.as_mut_slice() else {
        return None;
    };
    let mut budget = MetadataStats::default();
    if ProjectFileKind::of_name(&file.path) != Some(kind)
        || !entry.memberships.is_empty()
        || !entry.results.is_empty()
    {
        return None;
    }
    let earlier: Vec<_> = kind.names().take_while(|name| *name != file.path).collect();
    if entry.absent.len() != earlier.len()
        || entry.absent.iter().any(|a| !earlier.contains(&a.as_str()))
    {
        return None;
    }
    for name in &earlier {
        if !matches!(fresh::open(&dir.join(name)), Ok(None)) {
            return None;
        }
    }
    let (bytes, identity) = fresh::read(&dir.join(&file.path), &mut budget).ok()??;
    if hex(&Sha256::digest(&bytes)) != file.sha256 {
        return None;
    }
    let refreshed = file.identity != identity;
    file.identity = identity;
    let name = file.path.clone();
    Some((
        ProjectFile {
            kind,
            name,
            contents: text(bytes)?,
        },
        refreshed,
    ))
}

impl Captured {
    /// The decision boundary: the selected file and its precedence are
    /// unchanged since capture, or nothing was selected and still is not.
    pub(crate) fn unchanged(&self, kind: ProjectFileKind) -> bool {
        match &self.selection {
            Some((dir, entry)) => {
                let mut entry = entry.clone();
                validate(&mut entry, dir, kind).is_some_and(|(file, refreshed)| {
                    !refreshed && self.files.first() == Some(&file)
                })
            }
            None => self.files.is_empty(),
        }
    }
}

/// The exec and classify classification of a `make`, `just` or `task` argv
/// with its captured project file: the registry first without endpoint
/// facts, otherwise with fresh, revalidated facts, exactly as other argv.
/// `None` for any other program.
pub(crate) fn classify(argv: &[OsString]) -> Option<(Classification, Outcome)> {
    let kind = kind(argv)?;
    let unknown = super::unknown;
    let Ok(cwd) = std::env::current_dir() else {
        return Some((unknown(), Outcome::None));
    };
    // Make's environment can select other or additional makefiles; then no
    // file is captured and a graph recognizer cannot trace one.
    let selection_env = kind == ProjectFileKind::Makefile
        && ["MAKEFLAGS", "GNUMAKEFLAGS", "MFLAGS", "MAKEFILES"]
            .iter()
            .any(|key| std::env::var_os(key).is_some());
    let captured = if selection_env {
        Captured {
            files: Vec::new(),
            cache: Outcome::None,
            selection: None,
        }
    } else {
        capture(kind, &cwd)
    };
    let files = captured.files.as_slice();
    let direct = arc_detector::analyze_argv_with_project(argv, None, files).0;
    let now = || arc_ipc::locality::now_ms().unwrap_or(0);
    let result = if direct.locality.is_local_compute() {
        direct
    } else {
        match super::super::capture_argv(argv).filter(|context| context.is_valid_at(now())) {
            None => unknown(),
            Some(context) => {
                let result =
                    arc_detector::analyze_argv_with_project(argv, Some((&context, now())), files).0;
                if super::super::proof::revalidate_context(&context) && context.is_valid_at(now()) {
                    result
                } else {
                    unknown()
                }
            }
        }
    };
    let result = if captured.unchanged(kind) {
        result
    } else {
        unknown()
    };
    Some((result, captured.cache))
}

#[cfg(test)]
#[path = "project_files_tests.rs"]
mod tests;
