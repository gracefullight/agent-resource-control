//! Lane B's birth recognizer: the directory where an ARC-tracked build ran
//! (SRS 12.10, 12.4; conversation-cache contract, lane-owned).
//!
//! The route captures only an argv whose program is a known build or test
//! tool (directly, or as the first word of `sh -c`). After the command
//! exits, its working directory is read once: canonical path and
//! `(device, inode)`. The claim is the *scope* (`cache_scope`), never a
//! cache: the daemon applies the project catalogue to the scope's entries
//! and accepts a catalogue directory only when its creation time falls
//! inside a recorded tracked run in that scope (registration to exit). So
//! neither the argv, the program name nor a directory name is ownership
//! evidence on its own; the managed route joined to the OS identity is.
//!
//! `/`, `HOME` and every ancestor of `HOME` are never a scope: global
//! dependency stores (`~/.gradle`, `~/.cache`) are not project caches.
use arc_ipc::sweep::{
    birth::{BirthClaim, BirthEvent, Recognizer, LEVEL_PROVEN},
    SweepKind,
};
use std::{
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
};

/// `resource_objects.resource_type` of a tracked build's directory.
pub(super) const RESOURCE_TYPE: &str = "cache_scope";

/// Programs whose runs may create rebuildable caches in their cwd. Bun is
/// not listed: its managed script route (`bun run`) already negotiates
/// with the daemon on a fixed request sequence, and a JS cache it leaves is
/// still recognized after any npm, pnpm, yarn, vite or next run there.
/// General interpreters (`python3`, `node`) are not listed either: running a
/// script is not a build, so it proves no cache ownership.
const BUILD_TOOLS: [&str; 30] = [
    "cargo",
    "npm",
    "npx",
    "pnpm",
    "yarn",
    "deno",
    "next",
    "vite",
    "vitest",
    "jest",
    "tsc",
    "turbo",
    "nx",
    "make",
    "gmake",
    "cmake",
    "ninja",
    "gradle",
    "gradlew",
    "mvn",
    "mvnw",
    "xcodebuild",
    "swift",
    "go",
    "pytest",
    "tox",
    "dotnet",
    "flutter",
    "dart",
    "bazel",
];
const SHELLS: [&str; 3] = ["sh", "bash", "zsh"];

pub(super) struct Cache;

pub(super) static RECOGNIZER: Cache = Cache;

fn tool(program: &OsStr) -> bool {
    Path::new(program)
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| BUILD_TOOLS.contains(&name))
}

/// `<tool> ...`, or `<shell> -c '<tool> ...'`.
fn build(argv: &[OsString]) -> bool {
    let Some(program) = argv.first() else {
        return false;
    };
    if tool(program) {
        return true;
    }
    let shell = Path::new(program)
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| SHELLS.contains(&name));
    shell
        && argv.get(1).is_some_and(|flag| flag == "-c")
        && argv
            .get(2)
            .and_then(|script| script.to_str())
            .and_then(|script| script.split_whitespace().next())
            .is_some_and(|word| tool(OsStr::new(word)))
}

/// Whether `dir` is `/`, `HOME` or an ancestor of `HOME`.
fn excluded(dir: &Path) -> bool {
    if dir.parent().is_none() {
        return true;
    }
    std::env::var_os("HOME")
        .map(|home| fs::canonicalize(&home).unwrap_or_else(|_| home.into()))
        .is_some_and(|home| home.starts_with(dir))
}

/// The scope claim for the run's working directory.
fn claim(cwd: &Path, exit_code: Option<i32>) -> Option<BirthClaim> {
    let canonical = fs::canonicalize(cwd).ok()?;
    let metadata = fs::symlink_metadata(&canonical).ok()?;
    if !metadata.file_type().is_dir() || excluded(&canonical) {
        return None;
    }
    let path = canonical.to_str()?.to_owned();
    let file_identity = format!("{}:{}", metadata.dev(), metadata.ino());
    let exit = match exit_code {
        Some(code) => format!("exit_status:{code}"),
        None => "exit_status:signalled".into(),
    };
    Some(BirthClaim {
        resource_type: RESOURCE_TYPE.into(),
        // The object, not the name: a later directory at the same path is
        // another scope.
        resource_identity: format!("{file_identity}@{path}"),
        canonical_path: Some(path),
        canonical_file_identity: Some(file_identity),
        process: None,
        ownership_level: LEVEL_PROVEN.into(),
        evidence: vec![
            "managed_route:tracked_build_cwd".into(),
            exit,
            "os_identity:device_inode".into(),
        ],
    })
}

impl Recognizer for Cache {
    fn kind(&self) -> SweepKind {
        SweepKind::Cache
    }
    fn interested(&self, argv: &[OsString]) -> bool {
        build(argv)
    }
    fn recognize(&self, event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        event
            .cwd
            .and_then(|cwd| claim(cwd, event.exit_code))
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_build_tools_and_shell_wrapped_build_tools_are_observed() {
        assert!(build(&argv(&["cargo", "build"])));
        assert!(build(&argv(&["/usr/local/bin/pnpm", "install"])));
        assert!(build(&argv(&["./gradlew", "assemble"])));
        assert!(build(&argv(&["sh", "-c", "npm run build && echo ok"])));
        assert!(!build(&argv(&["sh", "-c", "echo cargo"])));
        assert!(!build(&argv(&["git", "status"])));
        assert!(!build(&argv(&["bun", "run", "build"])));
        assert!(!build(&argv(&["sh", "build.sh"])));
        assert!(!build(&argv(&["python3", "script.py"])));
        assert!(!build(&argv(&["/usr/bin/python3"])));
        assert!(!build(&[]));
    }

    #[test]
    fn the_scope_is_the_canonical_directory_and_root_or_home_never_is() {
        let base = std::env::temp_dir().join(format!("arc-cache-birth-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("project")).unwrap();
        let project = fs::canonicalize(base.join("project")).unwrap();
        let claim = claim(&project, Some(0)).unwrap();
        let m = fs::symlink_metadata(&project).unwrap();
        let identity = format!("{}:{}", m.dev(), m.ino());
        assert_eq!(claim.resource_type, RESOURCE_TYPE);
        assert_eq!(claim.canonical_path.as_deref(), project.to_str());
        assert_eq!(claim.canonical_file_identity.as_deref(), Some(&*identity));
        assert_eq!(
            claim.resource_identity,
            format!("{identity}@{}", project.display())
        );
        assert_eq!(claim.ownership_level, LEVEL_PROVEN);
        assert!(claim.evidence.contains(&"exit_status:0".to_owned()));
        assert!(super::claim(Path::new("/"), Some(0)).is_none());
        assert!(super::claim(&base.join("missing"), Some(0)).is_none());
        fs::write(base.join("file"), b"x").unwrap();
        assert!(super::claim(&base.join("file"), Some(0)).is_none());
        fs::remove_dir_all(&base).unwrap();
    }
}
