//! Lane A's birth recognizer (owned-resources contract seam; lane-owned):
//! `git worktree add` run through the managed exec route (SRS 12.9, 12.4).
//!
//! The route captures only an argv whose subcommand is `worktree add`. After
//! the command exits with status 0, the target directory it named is read
//! once: its canonical path, its `(device, inode)` and the `.git` file that
//! makes it a linked worktree. The claim is `PROVEN` because the managed
//! route ran the creating command for a tracked job and session and the
//! object is joined to its OS identity; the argv and the path's name are
//! never evidence on their own. A failed or signalled command, a missing or
//! non-directory target, a symlinked target, or a directory without a
//! `gitdir:` file claims nothing.
//!
//! No vendor worktree hook is used as `ATTESTED` evidence: Lane A cites no
//! official vendor documentation for one, so every claim here is `PROVEN`
//! from the managed route alone.
use arc_ipc::sweep::{
    birth::{BirthClaim, BirthEvent, Recognizer, LEVEL_PROVEN},
    SweepKind,
};
use std::{
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// `resource_objects.resource_type` of a linked Git worktree.
pub(super) const RESOURCE_TYPE: &str = "git_worktree";

pub(super) struct Worktree;

pub(super) static RECOGNIZER: Worktree = Worktree;

/// `git` global options that take a separate value.
const GLOBAL_WITH_VALUE: [&str; 6] = [
    "-C",
    "-c",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--config-env",
];
/// `git worktree add` options that take a separate value.
const ADD_WITH_VALUE: [&str; 3] = ["-b", "-B", "--reason"];

/// The `worktree add` command line: the `-C` directories (in order) and
/// the arguments after `add`; `None` for any other command.
fn split(argv: &[OsString]) -> Option<(Vec<&OsStr>, &[OsString])> {
    let program = Path::new(argv.first()?).file_name()?;
    if program != "git" {
        return None;
    }
    let mut directories = Vec::new();
    let mut index = 1;
    while let Some(arg) = argv.get(index) {
        let text = arg.to_str()?;
        if text == "worktree" {
            return (argv.get(index + 1)? == "add").then(|| (directories, &argv[index + 2..]));
        }
        if !text.starts_with('-') {
            return None;
        }
        if GLOBAL_WITH_VALUE.contains(&text) {
            let value = argv.get(index + 1)?;
            if text == "-C" {
                directories.push(value.as_os_str());
            }
            index += 2;
        } else {
            index += 1;
        }
    }
    None
}

/// The `<path>` operand of `git worktree add [options] <path> [<commit-ish>]`.
fn target(args: &[OsString]) -> Option<&OsStr> {
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        let text = arg.to_str();
        match text {
            Some("--") => return args.get(index + 1).map(OsString::as_os_str),
            Some(option) if ADD_WITH_VALUE.contains(&option) => index += 2,
            Some(option) if option.starts_with('-') && option.len() > 1 => index += 1,
            _ => return Some(arg.as_os_str()),
        }
    }
    None
}

/// Resolve the operand the way `git` did: relative to the cwd, then to each
/// `-C` directory in turn.
fn resolve(cwd: &Path, directories: &[&OsStr], path: &OsStr) -> PathBuf {
    let mut base = cwd.to_path_buf();
    for directory in directories {
        base = base.join(directory);
    }
    base.join(path)
}

/// A linked worktree's `.git` is a file naming its administrative directory.
fn linked(directory: &Path) -> bool {
    let marker = directory.join(".git");
    fs::symlink_metadata(&marker).is_ok_and(|m| m.file_type().is_file())
        && fs::read(&marker)
            .is_ok_and(|bytes| bytes.len() <= 4096 && bytes.starts_with(b"gitdir: "))
}

/// The claim for an existing linked worktree at `path`, as born now.
fn claim(path: &Path) -> Option<BirthClaim> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.file_type().is_dir() {
        return None;
    }
    let canonical = fs::canonicalize(path).ok()?;
    let identity = fs::symlink_metadata(&canonical).ok()?;
    if identity.dev() != metadata.dev() || identity.ino() != metadata.ino() || !linked(&canonical) {
        return None;
    }
    let canonical = canonical.to_str()?.to_owned();
    let file_identity = format!("{}:{}", identity.dev(), identity.ino());
    Some(BirthClaim {
        resource_type: RESOURCE_TYPE.into(),
        // The object, not the name: a later worktree at the same path is a
        // different resource.
        resource_identity: format!("{file_identity}@{canonical}"),
        canonical_path: Some(canonical),
        canonical_file_identity: Some(file_identity),
        process: None,
        ownership_level: LEVEL_PROVEN.into(),
        evidence: vec![
            "managed_route:git_worktree_add".into(),
            "exit_status:0".into(),
            "os_identity:device_inode".into(),
            "linked_worktree:gitdir_file".into(),
        ],
    })
}

impl Recognizer for Worktree {
    fn kind(&self) -> SweepKind {
        SweepKind::Worktree
    }
    fn interested(&self, argv: &[OsString]) -> bool {
        split(argv).is_some()
    }
    fn recognize(&self, event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        let (Some(0), Some(cwd)) = (event.exit_code, event.cwd) else {
            return Vec::new();
        };
        let Some((directories, args)) = split(event.argv) else {
            return Vec::new();
        };
        target(args)
            .and_then(|path| claim(&resolve(cwd, &directories, path)))
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::{
        jobs::JobId,
        sweep::birth::{BirthReport, BirthSource},
    };

    fn argv(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_a_worktree_add_command_line_is_of_interest() {
        let yes = [
            argv(&["git", "worktree", "add", "../wt"]),
            argv(&[
                "/usr/bin/git",
                "-C",
                "repo",
                "-c",
                "a=b",
                "worktree",
                "add",
                "x",
            ]),
        ];
        for line in yes {
            assert!(RECOGNIZER.interested(&line), "{line:?}");
        }
        let no = [
            argv(&["git", "worktree", "list"]),
            argv(&["git", "status"]),
            argv(&["sh", "-c", "git worktree add x"]),
            argv(&["gitx", "worktree", "add", "x"]),
            argv(&["git"]),
            argv(&["git", "-C"]),
        ];
        for line in no {
            assert!(!RECOGNIZER.interested(&line), "{line:?}");
        }
    }

    #[test]
    fn the_target_operand_skips_options_and_their_values() {
        let cases: [(&[&str], Option<&str>); 6] = [
            (&["../wt"], Some("../wt")),
            (&["-b", "topic", "--detach", "wt", "main"], Some("wt")),
            (&["--lock", "--reason", "why", "-f", "wt"], Some("wt")),
            (&["--", "-odd"], Some("-odd")),
            (&["-q"], None),
            (&[], None),
        ];
        for (args, expected) in cases {
            let args = argv(args);
            assert_eq!(target(&args).and_then(OsStr::to_str), expected, "{args:?}");
        }
        let base = resolve(
            Path::new("/a"),
            &[OsStr::new("b"), OsStr::new("/c")],
            OsStr::new("d"),
        );
        assert_eq!(base, Path::new("/c/d"));
    }

    #[test]
    fn a_successful_add_of_a_linked_worktree_is_a_proven_claim_and_nothing_else_is() {
        let root = std::env::temp_dir().join(format!(
            "arc-birth-worktree-{}-{}",
            std::process::id(),
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let wt = root.join("wt");
        fs::create_dir_all(&wt).unwrap();
        let job = JobId::try_from(arc_core::process_identity::random_job_id().unwrap()).unwrap();
        let line = argv(&["git", "worktree", "add", "wt"]);
        let event = |exit_code| BirthEvent {
            source: BirthSource::Exec,
            argv: &line,
            cwd: Some(&root),
            exit_code,
            process: None,
            uid: 501,
            executable: None,
            job_id: &job,
            session_key: None,
            lease_id: None,
            record_path: None,
        };
        // No `.git` file: not a linked worktree.
        assert!(RECOGNIZER.recognize(&event(Some(0))).is_empty());
        fs::write(wt.join(".git"), "gitdir: /repo/.git/worktrees/wt\n").unwrap();
        assert!(RECOGNIZER.recognize(&event(Some(1))).is_empty());
        assert!(RECOGNIZER.recognize(&event(None)).is_empty());
        let claims = RECOGNIZER.recognize(&event(Some(0)));
        assert_eq!(claims.len(), 1);
        let claim = &claims[0];
        let canonical = fs::canonicalize(&wt).unwrap();
        let meta = fs::metadata(&canonical).unwrap();
        assert_eq!(claim.canonical_path.as_deref(), canonical.to_str());
        let file = format!("{}:{}", meta.dev(), meta.ino());
        assert_eq!(
            claim.canonical_file_identity.as_deref(),
            Some(file.as_str())
        );
        assert_eq!(claim.ownership_level, LEVEL_PROVEN);
        assert!(!claim.evidence.iter().any(|e| e.contains('/')));
        let report = BirthReport {
            kind: SweepKind::Worktree,
            source: BirthSource::Exec,
            job_id: job.clone(),
            observer: arc_ipc::jobs::ProcessIdentity {
                pid: 1,
                start_token: "1".into(),
                boot_id: "0".repeat(36),
            },
            claim: claim.clone(),
            uid: 501,
            executable: None,
            session_key: None,
            lease_id: None,
            exit_code: Some(0),
            observed_at_ms: 1,
            record_path: None,
            lease_open: None,
        };
        assert!(report.is_valid());
        // A symlink at the target is never followed into a claim.
        let link = root.join("link");
        std::os::unix::fs::symlink(&wt, &link).unwrap();
        let line = argv(&["git", "worktree", "add", "link"]);
        let linked = BirthEvent {
            argv: &line,
            ..event(Some(0))
        };
        assert!(RECOGNIZER.recognize(&linked).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }
}
