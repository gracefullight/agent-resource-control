//! TRF-020/TRF-021 job fingerprint (Lane A).
//!
//! Frozen contract (`.arc-verify/phase-4-traffic-polish/contract.md`):
//! `identity_digest` = SHA-256 over canonical argv, cwd, executable
//! identity, the digest of the full environment and the project key;
//! `command_digest` = SHA-256 over canonical argv, cwd and project key. The
//! source tree is read only through the git executable named by
//! `ARC_GIT_EXECUTABLE` (`git rev-parse` and `git --no-optional-locks status
//! --porcelain=v2 -z --untracked-files=all` plus the dirty files' size and
//! mtime) under a bounded timeout; unset, failing or timed-out git means an
//! unknown tree. `coalescible_io` is true only with no controlling TTY, no
//! terminal on fds 0-2 and stdin at `/dev/null`.
//!
//! Only Test, Lint and Typecheck jobs get a fingerprint, so git never runs
//! for any other job; any other unknown part sends no fingerprint at all.
//! Nothing but the digests leaves this process.
mod git;
use arc_detector::JobClass;
use arc_ipc::traffic::scheduling::{JobFingerprint, SourceTreeIdentity};
use sha2::{Digest, Sha256};
use std::{
    ffi::{OsStr, OsString},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

const COMMAND_DOMAIN: &[u8] = b"arc.traffic.command.v1\0";
const IDENTITY_DOMAIN: &[u8] = b"arc.traffic.identity.v1\0";
const ENVIRONMENT_DOMAIN: &[u8] = b"arc.traffic.environment.v1\0";
const MAX_ANCESTORS: usize = 64;

pub(super) fn collect(
    argv: &[OsString],
    env: &[(OsString, OsString)],
    classification: &arc_detector::Classification,
) -> Option<JobFingerprint> {
    if !matches!(
        classification.classification,
        JobClass::Test | JobClass::Lint | JobClass::Typecheck
    ) {
        return None;
    }
    let cwd = std::env::current_dir().ok()?.canonicalize().ok()?;
    let executable = executable_identity(argv.first()?, env, &cwd)?;
    let project = cwd
        .ancestors()
        .take(MAX_ANCESTORS)
        .find(|ancestor| ancestor.join(".git").symlink_metadata().is_ok())
        .unwrap_or(&cwd)
        .to_path_buf();
    let mut command = Sha256::new();
    command.update(COMMAND_DOMAIN);
    for arg in argv {
        field(&mut command, arg.as_bytes());
    }
    field(&mut command, b"\0cwd");
    field(&mut command, cwd.as_os_str().as_bytes());
    field(&mut command, project.as_os_str().as_bytes());
    let command = hex(command);
    let mut identity = Sha256::new();
    identity.update(IDENTITY_DOMAIN);
    field(&mut identity, command.as_bytes());
    field(&mut identity, &executable);
    field(&mut identity, environment_digest(env).as_bytes());
    Some(JobFingerprint {
        identity_digest: hex(identity),
        command_digest: command,
        source_tree: source_tree(env),
        coalescible_io: coalescible_io(),
    })
}

/// The source tree of this process's working directory, or `None` when it
/// is unknown. The joiner re-reads it before replaying a twin's result.
pub(super) fn source_tree(env: &[(OsString, OsString)]) -> Option<SourceTreeIdentity> {
    let cwd = std::env::current_dir().ok()?;
    let git = env
        .iter()
        .find(|(name, _)| name == arc_detector::admission_facts::GIT_EXECUTABLE_ENV)
        .map(|(_, value)| PathBuf::from(value))
        .filter(|path| path.is_absolute())?;
    git::identity(&git, &cwd)
}

/// No controlling terminal, no terminal on fds 0-2, and stdin is
/// `/dev/null` (a pipe or file is unknown input, so never coalescible).
pub(super) fn coalescible_io() -> bool {
    // SAFETY: isatty only inspects the descriptor table.
    if (0..3).any(|fd| unsafe { libc::isatty(fd) } == 1) {
        return false;
    }
    // SAFETY: a valid C string; the descriptor, if any, is closed at once.
    let tty = unsafe {
        libc::open(
            c"/dev/tty".as_ptr(),
            libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC,
        )
    };
    if tty >= 0 {
        unsafe { libc::close(tty) };
        return false;
    }
    let Ok(null) = std::fs::metadata("/dev/null") else {
        return false;
    };
    // SAFETY: fstat writes only into the zeroed buffer it is given.
    let mut stdin: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(0, &mut stdin) } != 0 {
        return false;
    }
    (stdin.st_mode & libc::S_IFMT) == libc::S_IFCHR
        && stdin.st_dev as u64 == null.dev()
        && stdin.st_ino as u64 == null.ino()
        && stdin.st_rdev as u64 == null.rdev()
}

/// The canonical path and file identity of the program `argv[0]` names:
/// a path relative to the working directory, else a `PATH` search.
fn executable_identity(
    program: &OsStr,
    env: &[(OsString, OsString)],
    cwd: &Path,
) -> Option<Vec<u8>> {
    let candidate = if program.as_bytes().contains(&b'/') {
        Some(cwd.join(program))
    } else {
        let path = env.iter().find(|(name, _)| name == "PATH")?.1.clone();
        std::env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(program))
            .find(|file| {
                file.metadata()
                    .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)
            })
    }?;
    let path = candidate.canonicalize().ok()?;
    let meta = path.metadata().ok()?;
    let mut bytes = path.as_os_str().as_bytes().to_vec();
    for value in [
        meta.dev(),
        meta.ino(),
        meta.size(),
        meta.mtime() as u64,
        meta.mtime_nsec() as u64,
        u64::from(meta.mode()),
    ] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    Some(bytes)
}

/// One digest of every environment entry, sorted by name.
fn environment_digest(env: &[(OsString, OsString)]) -> String {
    let mut entries: Vec<_> = env.iter().collect();
    entries.sort();
    let mut digest = Sha256::new();
    digest.update(ENVIRONMENT_DOMAIN);
    for (name, value) in entries {
        field(&mut digest, name.as_bytes());
        field(&mut digest, value.as_bytes());
    }
    hex(digest)
}

/// A length-prefixed field, so no two field sequences share a digest input.
fn field(digest: &mut Sha256, bytes: &[u8]) {
    digest.update((bytes.len() as u64).to_be_bytes());
    digest.update(bytes);
}

fn hex(digest: Sha256) -> String {
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect()
    }

    #[test]
    fn the_environment_digest_covers_every_entry_in_any_order() {
        let one = environment_digest(&env(&[("A", "1"), ("B", "2")]));
        assert_eq!(one, environment_digest(&env(&[("B", "2"), ("A", "1")])));
        assert_ne!(one, environment_digest(&env(&[("A", "1"), ("B", "3")])));
        assert_ne!(
            one,
            environment_digest(&env(&[("A", "1"), ("B", "2"), ("C", "")]))
        );
        assert_ne!(
            environment_digest(&env(&[("AB", "")])),
            environment_digest(&env(&[("A", "B")]))
        );
        assert_eq!(one.len(), 64);
    }

    #[test]
    fn an_unset_relative_or_failing_git_executable_is_an_unknown_tree() {
        assert_eq!(source_tree(&env(&[])), None);
        assert_eq!(source_tree(&env(&[("ARC_GIT_EXECUTABLE", "git")])), None);
        assert_eq!(
            source_tree(&env(&[("ARC_GIT_EXECUTABLE", "/nonexistent/arc/git")])),
            None
        );
        assert_eq!(
            source_tree(&env(&[("ARC_GIT_EXECUTABLE", "/usr/bin/false")])),
            None
        );
    }

    #[test]
    fn only_test_lint_and_typecheck_jobs_get_a_fingerprint() {
        let argv = [OsString::from("/bin/sh")];
        let classify = |class| arc_detector::Classification {
            classification: class,
            ..arc_detector::classify_argv(&["cargo".into(), "test".into()])
        };
        for class in [JobClass::Build, JobClass::Unknown] {
            assert_eq!(collect(&argv, &env(&[]), &classify(class)), None);
        }
        let fingerprint = collect(&argv, &env(&[]), &classify(JobClass::Test)).unwrap();
        assert!(fingerprint.is_valid());
        assert_eq!(fingerprint.source_tree, None);
    }
}
