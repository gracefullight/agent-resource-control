//! The filesystem side of one root's pass (blocking; never on the writer):
//! the walk that finds repositories and catalogued directories, Git's
//! ignore and tracked-file answers, and the per-candidate tree readings.
//! Only names and `lstat` metadata are read, never file contents; symlinks
//! are never followed and another filesystem is never entered.
use super::{
    catalogue::{self, Class},
    git,
    identity::{GroupIdentity, Node},
};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::Instant,
};

/// Entries one walk or tree reading visits at most.
pub(crate) const MAX_ENTRIES: u64 = 200_000;
/// Directory depth one walk descends at most.
pub(crate) const MAX_DEPTH: usize = 64;

/// One catalogued directory inside a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) node: Node,
    pub(crate) class: Class,
    pub(crate) name: String,
}

/// One Git repository: a directory holding `.git` (a directory, or the
/// file of a worktree or submodule). Nested repositories are separate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repository {
    pub(crate) path: PathBuf,
    pub(crate) found: Vec<Found>,
    /// A root lockfile makes all its `node_modules/` one candidate.
    pub(crate) node_lockfile: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RootWalk {
    pub(crate) repositories: Vec<Repository>,
    /// Folders directly under the root holding no repository.
    pub(crate) inventory: Vec<PathBuf>,
    pub(crate) complete: bool,
}

fn listing(path: &Path) -> Option<Vec<(String, fs::Metadata)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(path).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        // Non-UTF-8 names are never catalogued; keep them out of matching.
        let Some(text) = name.to_str() else { continue };
        let metadata = fs::symlink_metadata(entry.path()).ok()?;
        entries.push((text.to_owned(), metadata));
    }
    Some(entries)
}

/// Walk one registered root (canonical, on `device`).
pub(crate) fn walk(root: &Path, device: u64, deadline: Instant) -> RootWalk {
    if root
        .components()
        .any(|part| catalogue::staging_name(part.as_os_str().as_bytes()))
    {
        return RootWalk::default();
    }
    struct Pending {
        path: PathBuf,
        repo: Option<usize>,
        depth: usize,
        top: Option<usize>,
        inside_candidate: bool,
    }
    let mut result = RootWalk {
        complete: true,
        ..RootWalk::default()
    };
    let mut tops: Vec<(PathBuf, bool)> = Vec::new();
    let mut stack = vec![Pending {
        path: root.to_path_buf(),
        repo: None,
        depth: 0,
        top: None,
        inside_candidate: false,
    }];
    let mut visited = 0u64;
    while let Some(dir) = stack.pop() {
        if visited >= MAX_ENTRIES || Instant::now() >= deadline {
            result.complete = false;
            break;
        }
        let Some(entries) = listing(&dir.path) else {
            result.complete = false;
            continue;
        };
        visited += entries.len() as u64 + 1;
        let names: Vec<String> = entries.iter().map(|(name, _)| name.clone()).collect();
        let mut repo = dir.repo;
        let mut inside_candidate = dir.inside_candidate;
        if entries
            .iter()
            .any(|(name, metadata)| name == ".git" && (metadata.is_dir() || metadata.is_file()))
        {
            result.repositories.push(Repository {
                path: dir.path.clone(),
                found: Vec::new(),
                node_lockfile: names
                    .iter()
                    .any(|name| catalogue::NODE_LOCKFILES.contains(&name.as_str())),
            });
            repo = Some(result.repositories.len() - 1);
            inside_candidate = false;
            if let Some(top) = dir.top {
                tops[top].1 = true;
            }
        }
        for (name, metadata) in &entries {
            if !metadata.file_type().is_dir()
                || name == ".git"
                || catalogue::staging_name(name.as_bytes())
            {
                continue;
            }
            let path = dir.path.join(name);
            let mut in_candidate = inside_candidate;
            if let (Some(index), false, Some(class), Some(path_text)) = (
                repo,
                inside_candidate,
                catalogue::classify(name, &names),
                path.to_str(),
            ) {
                result.repositories[index].found.push(Found {
                    node: Node {
                        path: path_text.to_owned(),
                        device: metadata.dev(),
                        inode: metadata.ino(),
                    },
                    class,
                    name: name.clone(),
                });
                in_candidate = true;
            }
            if metadata.dev() != device {
                continue;
            }
            if dir.depth + 1 > MAX_DEPTH {
                result.complete = false;
                continue;
            }
            let top = if dir.depth == 0 && repo.is_none() {
                tops.push((path.clone(), false));
                Some(tops.len() - 1)
            } else {
                dir.top
            };
            stack.push(Pending {
                path,
                repo,
                depth: dir.depth + 1,
                top,
                inside_candidate: in_candidate,
            });
        }
    }
    result.inventory = tops
        .into_iter()
        .filter(|(_, has_repo)| !has_repo)
        .map(|(path, _)| path)
        .collect();
    if result.repositories.is_empty() && result.inventory.is_empty() && result.complete {
        result.inventory.push(root.to_path_buf());
    }
    result
}

fn relative(repo: &Path, found: &Found) -> Option<Vec<u8>> {
    Path::new(&found.node.path)
        .strip_prefix(repo)
        .ok()
        .map(|path| path.as_os_str().as_bytes().to_vec())
}

fn nul_set(bytes: &[u8]) -> HashSet<Vec<u8>> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|item| !item.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

/// One candidate: a catalogued, gitignored directory, or every
/// `node_modules/` of a repository with a root lockfile, primary first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) class: Class,
    pub(crate) members: Vec<Node>,
}

/// The candidates of one repository: catalogue ∩ `git check-ignore`,
/// minus any directory holding a tracked file.
pub(crate) fn groups(repo: &Repository, deadline: Instant) -> Result<Vec<Group>, &'static str> {
    if repo.found.is_empty() {
        return Ok(Vec::new());
    }
    let paths: Vec<Vec<u8>> = repo
        .found
        .iter()
        .map(|found| relative(&repo.path, found).ok_or("PATH_OUTSIDE_REPOSITORY"))
        .collect::<Result<_, _>>()?;
    let mut input = Vec::new();
    for path in &paths {
        input.extend_from_slice(path);
        input.push(0);
    }
    let ignored = nul_set(&git::run(
        &repo.path,
        &["check-ignore", "--stdin", "-z"],
        Some(input),
        deadline,
    )?);
    let tracked = nul_set(&git::run(&repo.path, &["ls-files", "-z"], None, deadline)?);
    let eligible = |path: &[u8]| {
        ignored.contains(path)
            && !tracked.iter().any(|file| {
                file == path || (file.starts_with(path) && file.get(path.len()) == Some(&b'/'))
            })
    };
    let mut found: Vec<(&Found, &Vec<u8>)> = repo.found.iter().zip(&paths).collect();
    let mut result = Vec::new();
    if repo.node_lockfile {
        let (modules, rest): (Vec<_>, Vec<_>) = found
            .into_iter()
            .partition(|(found, path)| found.name == "node_modules" && hoisted_path(path));
        found = rest;
        // Hoisted installs are judged at the root: all together or none.
        if let Some(index) = modules
            .iter()
            .position(|(_, path)| *path == b"node_modules")
            .filter(|_| modules.iter().all(|(_, path)| eligible(path)))
        {
            let mut members = vec![modules[index].0.node.clone()];
            members.extend(
                modules
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != index)
                    .map(|(_, (found, _))| found.node.clone()),
            );
            result.push(Group {
                class: Class::Dependency,
                members,
            });
        }
    }
    result.extend(
        found
            .into_iter()
            .filter(|(_, path)| eligible(path))
            .map(|(found, _)| Group {
                class: found.class,
                members: vec![found.node.clone()],
            }),
    );
    Ok(result)
}

fn hoisted_path(path: &[u8]) -> bool {
    let parts: Vec<_> = path.split(|byte| *byte == b'/').collect();
    matches!(
        parts.as_slice(),
        [b"node_modules"] | [b"packages", _, b"node_modules"]
    )
}

/// Recheck catalogue markers and Git's answers after the discovery pass.
pub(crate) fn still_eligible(identity: &GroupIdentity, class: Class, deadline: Instant) -> bool {
    let path = Path::new(&identity.repository);
    let Some(entries) = listing(path) else {
        return false;
    };
    if !entries
        .iter()
        .any(|(name, metadata)| name == ".git" && (metadata.is_dir() || metadata.is_file()))
    {
        return false;
    }
    let mut repo = Repository {
        path: path.to_owned(),
        found: Vec::new(),
        node_lockfile: entries
            .iter()
            .any(|(name, _)| catalogue::NODE_LOCKFILES.contains(&name.as_str())),
    };
    let mut add = |node: &Node| {
        let node_path = Path::new(&node.path);
        let Some(parent) = node_path.parent() else {
            return false;
        };
        let Some(name) = node_path.file_name().and_then(OsStr::to_str) else {
            return false;
        };
        let Some(siblings) = listing(parent) else {
            return false;
        };
        let names: Vec<_> = siblings.into_iter().map(|(name, _)| name).collect();
        if catalogue::classify(name, &names) != Some(class) {
            return false;
        }
        repo.found.push(Found {
            node: node.clone(),
            name: name.to_owned(),
            class,
        });
        true
    };
    if identity.members.is_empty() || !identity.members.iter().all(&mut add) {
        return false;
    }
    let hoisted = repo.node_lockfile
        && class == Class::Dependency
        && identity.members[0].path == path.join("node_modules").to_string_lossy();
    if let Some(packages) = hoisted
        .then(|| fs::read_dir(path.join("packages")).ok())
        .flatten()
    {
        for package in packages {
            let Ok(package) = package else { return false };
            if !package.file_type().is_ok_and(|ty| ty.is_dir()) {
                continue;
            }
            let modules = package.path().join("node_modules");
            if fs::symlink_metadata(&modules).is_ok()
                && !identity
                    .members
                    .iter()
                    .any(|node| Path::new(&node.path) == modules)
            {
                return false;
            }
        }
    }
    groups(&repo, deadline)
        .is_ok_and(|groups| groups.len() == 1 && groups[0].members == identity.members)
}

/// The newest `lstat` mtime under one directory (never atime).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TreeStats {
    pub(crate) newest_mtime_ms: u64,
    pub(crate) complete: bool,
    pub(crate) protection: Option<&'static str>,
}

pub(crate) fn mtime_ms(metadata: &fs::Metadata) -> u64 {
    let seconds = u64::try_from(metadata.mtime()).unwrap_or(0);
    let nanos = u64::try_from(metadata.mtime_nsec()).unwrap_or(0);
    seconds
        .saturating_mul(1000)
        .saturating_add(nanos / 1_000_000)
}

pub(crate) fn tree_stats(node: &Node, deadline: Instant) -> TreeStats {
    let root = PathBuf::from(&node.path);
    let Ok(top) = fs::symlink_metadata(&root) else {
        return TreeStats {
            newest_mtime_ms: 0,
            complete: false,
            protection: None,
        };
    };
    let mut stats = TreeStats {
        newest_mtime_ms: mtime_ms(&top),
        complete: top.file_type().is_dir(),
        protection: None,
    };
    let mut stack = vec![root];
    let mut visited = 1u64;
    while let Some(dir) = stack.pop() {
        if visited >= MAX_ENTRIES || Instant::now() >= deadline {
            stats.complete = false;
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            stats.complete = false;
            continue;
        };
        for entry in entries {
            let Ok(metadata) = entry
                .and_then(|entry| fs::symlink_metadata(entry.path()).map(|m| (entry.path(), m)))
            else {
                stats.complete = false;
                continue;
            };
            visited += 1;
            let (path, metadata) = metadata;
            if path
                .file_name()
                .is_some_and(|name| catalogue::protected_name(name.as_bytes()))
            {
                stats.protection = Some(arc_ipc::sweep::project::PROTECTION_PROJECT_DATA);
                return stats;
            }
            if metadata.dev() != node.device {
                stats.protection = Some(arc_ipc::sweep::project::PROTECTION_OTHER_FILESYSTEM);
                return stats;
            }
            stats.newest_mtime_ms = stats.newest_mtime_ms.max(mtime_ms(&metadata));
            if metadata.file_type().is_dir() && metadata.dev() == node.device {
                stack.push(path);
            }
        }
    }
    stats
}

/// The repository's last Git activity: the newer of the HEAD reflog and the
/// index mtime, with its source.
pub(crate) fn git_activity(repo: &Path, deadline: Instant) -> Option<(u64, &'static str)> {
    let output = git::run(
        repo,
        &[
            "rev-parse",
            "--git-path",
            "logs/HEAD",
            "--git-path",
            "index",
        ],
        None,
        deadline,
    )
    .ok()?;
    let text = String::from_utf8(output).ok()?;
    let mut lines = text.lines();
    let mut newest: Option<(u64, &'static str)> = None;
    for source in ["HEAD reflog", "index"] {
        let Some(line) = lines.next() else { break };
        if let Ok(metadata) = fs::symlink_metadata(repo.join(line)) {
            let at = mtime_ms(&metadata);
            if newest.is_none_or(|(best, _)| at > best) {
                newest = Some((at, source));
            }
        }
    }
    newest
}

/// Allocated bytes of every member (an estimate until deleted).
pub(crate) fn estimated_bytes(members: &[Node], deadline: Instant) -> u64 {
    use arc_platform::footprint::{allocated_bytes, Bounds, Footprint};
    members
        .iter()
        .map(|member| {
            match allocated_bytes(
                Path::new(&member.path),
                Bounds {
                    max_entries: arc_platform::footprint::MAX_ENTRIES,
                    deadline,
                },
            ) {
                Footprint::Complete(bytes) | Footprint::Partial(bytes) => bytes,
                Footprint::Unavailable => 0,
            }
        })
        .fold(0u64, u64::saturating_add)
}
