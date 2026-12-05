//! Lane B's birth recognizer (SRS 12.7, 12.4): a managed command carrying
//! `--user-data-dir=<dir>` (Chromium) or `--user-data-dir <dir>` (Playwright
//! MCP) names a dedicated browser profile.
//!
//! Documented Playwright MCP options only (retrieved 2026-12-02):
//! - <https://unpkg.com/@playwright/mcp@0.0.41/README.md>: `--user-data-dir
//!   <path>` "path to the user data directory", `--output-dir <path>` "path
//!   to the directory for output files", `--save-trace` "save the Playwright
//!   Trace of the session into the output directory", `--save-video <size>`
//!   "save the video of the session into the output directory",
//!   `--save-session` "save the Playwright MCP session into the output
//!   directory".
//! - <https://playwright.dev/mcp/configuration/options> (current release):
//!   `--user-data-dir`, `--output-dir` and `--save-session`; the trace and
//!   video flags are no longer listed there. No HAR option is documented, so
//!   a HAR is removed only as a file inside the claimed output directory.
//!
//! The claim records the profile's canonical path and `device:inode`, the
//! command's PID and start time and, as evidence, whether the command
//! created the directory (its birth time is not older than the command's
//! start). Only a profile a managed command created is ever deletable; a
//! reused directory adds the session's lease and nothing else (the daemon
//! records it as `ownership_unverified` unless a creating birth exists).
//! Playwright MCP's documented `--output-dir <path>` (where `--save-trace`,
//! `--save-video` and `--save-session` write the session's traces, videos
//! and session files) is claimed as the session's artifacts only when the
//! same command created both directories.
//!
//! The owner session, as the Reaper defines it, is the process that launched
//! this wrapper: its identity (PID, start time, boot) is recorded as the
//! evidence label `session <pid> <start> <boot>` (`session none` when the
//! wrapper was already orphaned, `session unknown` when it could not be
//! read, which the daemon treats as live).
//!
//! Never claimed: a personal Chrome, Edge or Firefox root under `HOME` (or a
//! directory containing one), `HOME` or one of its ancestors, the command's
//! cwd or one of its ancestors, and anything on a platform without a
//! comparable birth time. Executable names and path names are never
//! evidence.
use arc_ipc::sweep::{
    birth::{BirthClaim, BirthEvent, Recognizer, LEVEL_PROVEN},
    SweepKind,
};
use std::{
    ffi::OsString,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

/// `resource_objects.resource_type` of a dedicated profile.
pub(crate) const PROFILE: &str = "browser_profile";
/// `resource_objects.resource_type` of a session's artifact directory.
pub(crate) const ARTIFACTS: &str = "browser_artifacts";
pub(crate) const EVIDENCE_CREATED: &str = "created by command";
pub(crate) const EVIDENCE_EXISTING: &str = "existing directory";
const USER_DATA_DIR: &str = "--user-data-dir";
const OUTPUT_DIR: &str = "--output-dir";
const SAVE_FLAGS: [&str; 3] = ["--save-trace", "--save-video", "--save-session"];
/// Personal browser roots relative to `HOME` (macOS, then Linux).
pub(crate) const PERSONAL_ROOTS: [&str; 6] = [
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/Microsoft Edge",
    "Library/Application Support/Firefox",
    ".config/google-chrome",
    ".config/microsoft-edge",
    ".mozilla/firefox",
];
/// Clock slack between a process start and a directory birth time.
const SLACK_US: u64 = 2_000_000;

pub(super) struct Browser;

pub(super) static RECOGNIZER: Browser = Browser;

impl Recognizer for Browser {
    fn kind(&self) -> SweepKind {
        SweepKind::Browser
    }
    fn interested(&self, argv: &[OsString]) -> bool {
        option(argv, USER_DATA_DIR).is_some()
    }
    fn recognize(&self, event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        recognize(event, home().as_deref()).unwrap_or_default()
    }
}

/// The value of `--name=value` or `--name value`; the first occurrence.
fn option<'a>(argv: &'a [OsString], name: &str) -> Option<&'a [u8]> {
    let mut iter = argv.iter().skip(1);
    while let Some(arg) = iter.next() {
        let bytes = arg.as_bytes();
        if bytes == name.as_bytes() {
            return iter.next().map(|value| value.as_bytes());
        }
        if let Some(value) = bytes
            .strip_prefix(name.as_bytes())
            .and_then(|rest| rest.strip_prefix(b"="))
        {
            return Some(value);
        }
    }
    None
}

fn flag(argv: &[OsString], name: &str) -> bool {
    argv.iter().skip(1).any(|arg| {
        let bytes = arg.as_bytes();
        bytes == name.as_bytes()
            || bytes
                .strip_prefix(name.as_bytes())
                .is_some_and(|rest| rest.starts_with(b"="))
    })
}

fn home() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;
    std::fs::canonicalize(home).ok()
}

/// True when `path` is a personal root, inside one, or contains one.
pub(crate) fn personal(path: &Path, home: Option<&Path>) -> bool {
    let Some(home) = home else {
        return false;
    };
    PERSONAL_ROOTS.iter().any(|relative| {
        let root = home.join(relative);
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        path.starts_with(&root) || root.starts_with(path)
    })
}

/// A canonical directory and whether the command created it.
struct Dir {
    path: PathBuf,
    device: u64,
    inode: u64,
    created: bool,
}

fn directory(value: &[u8], event: &BirthEvent<'_>, home: Option<&Path>) -> Option<Dir> {
    let raw = Path::new(std::ffi::OsStr::from_bytes(value));
    if value.is_empty() || value.contains(&0) {
        return None;
    }
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        event.cwd?.join(raw)
    };
    let path = std::fs::canonicalize(joined).ok()?;
    let metadata = std::fs::symlink_metadata(&path).ok()?;
    let refused = !metadata.is_dir()
        || path.parent().is_none()
        || personal(&path, home)
        || home.is_some_and(|home| home.starts_with(&path))
        || event
            .cwd
            .and_then(|cwd| std::fs::canonicalize(cwd).ok())
            .is_some_and(|cwd| cwd.starts_with(&path));
    if refused {
        return None;
    }
    Some(Dir {
        created: created_by(&metadata, event),
        device: metadata.dev(),
        inode: metadata.ino(),
        path,
    })
}

/// The directory's birth time is not older than the command's start.
#[cfg(target_os = "macos")]
fn created_by(metadata: &std::fs::Metadata, event: &BirthEvent<'_>) -> bool {
    let Some(start_us) = event
        .process
        .and_then(|process| process.start_token.parse::<u64>().ok())
    else {
        return false;
    };
    let Ok(born) = metadata.created() else {
        return false;
    };
    let Ok(born) = born.duration_since(std::time::UNIX_EPOCH) else {
        return false;
    };
    u64::try_from(born.as_micros()).is_ok_and(|born| born.saturating_add(SLACK_US) >= start_us)
}

/// Elsewhere the start token is not wall time: never claimed as created.
#[cfg(not(target_os = "macos"))]
fn created_by(_metadata: &std::fs::Metadata, _event: &BirthEvent<'_>) -> bool {
    let _ = SLACK_US;
    false
}

/// The launching session's evidence label.
fn session() -> String {
    // SAFETY: getppid has no preconditions and cannot fail.
    let parent = unsafe { libc::getppid() };
    match u32::try_from(parent) {
        Ok(pid) if pid > 1 => match arc_core::process_identity::ProcessIdentity::capture(pid) {
            Ok(id) => format!("session {} {} {}", id.pid, id.start_token, id.boot_id),
            Err(_) => "session unknown".into(),
        },
        _ => "session none".into(),
    }
}

fn claim(
    kind: &str,
    dir: &Dir,
    event: &BirthEvent<'_>,
    mut evidence: Vec<String>,
) -> Option<BirthClaim> {
    let path = dir.path.to_str()?.to_owned();
    let file = format!("{}:{}", dir.device, dir.inode);
    evidence.insert(0, format!("managed {}", event.source.as_str()));
    evidence.push(session());
    Some(BirthClaim {
        resource_type: kind.into(),
        resource_identity: format!("{file}:{path}"),
        canonical_path: Some(path),
        canonical_file_identity: Some(file),
        process: event.process.cloned(),
        ownership_level: LEVEL_PROVEN.into(),
        evidence,
    })
}

fn recognize(event: &BirthEvent<'_>, home: Option<&Path>) -> Option<Vec<BirthClaim>> {
    let profile = directory(option(event.argv, USER_DATA_DIR)?, event, home)?;
    let origin = if profile.created {
        EVIDENCE_CREATED
    } else {
        EVIDENCE_EXISTING
    };
    let mut claims = vec![claim(
        PROFILE,
        &profile,
        event,
        vec![USER_DATA_DIR.into(), origin.into()],
    )?];
    let artifacts = option(event.argv, OUTPUT_DIR)
        .filter(|_| profile.created)
        .and_then(|value| directory(value, event, home))
        .filter(|dir| {
            dir.created
                && !dir.path.starts_with(&profile.path)
                && !profile.path.starts_with(&dir.path)
        });
    if let Some(dir) = artifacts {
        let mut evidence = vec![OUTPUT_DIR.to_owned(), EVIDENCE_CREATED.to_owned()];
        evidence.extend(
            SAVE_FLAGS
                .iter()
                .filter(|name| flag(event.argv, name))
                .map(|name| (*name).to_owned()),
        );
        claims.extend(claim(ARTIFACTS, &dir, event, evidence));
    }
    Some(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn both_documented_option_forms_are_read_and_nothing_else_is_interesting() {
        let equals = argv(&[
            "chromium",
            "--user-data-dir=/tmp/p",
            "--output-dir",
            "/tmp/o",
        ]);
        assert_eq!(option(&equals, USER_DATA_DIR), Some(&b"/tmp/p"[..]));
        assert_eq!(option(&equals, OUTPUT_DIR), Some(&b"/tmp/o"[..]));
        let spaced = argv(&["npx", "@playwright/mcp", "--user-data-dir", "/tmp/p"]);
        assert!(Browser.interested(&spaced));
        assert!(!Browser.interested(&argv(&["--user-data-dir=/x"])));
        assert!(!Browser.interested(&argv(&["chrome", "--user-data-directory=/x"])));
        assert!(flag(&argv(&["m", "--save-video=800x600"]), "--save-video"));
        assert!(!flag(&argv(&["m", "--save-videos"]), "--save-video"));
    }

    #[test]
    fn personal_roots_and_their_ancestors_are_personal() {
        let home = Path::new("/nonexistent-home");
        let chrome = home.join("Library/Application Support/Google/Chrome");
        assert!(personal(&chrome.join("Default"), Some(home)));
        assert!(personal(
            &home.join("Library/Application Support"),
            Some(home)
        ));
        assert!(personal(
            &home.join(".mozilla/firefox/x.default"),
            Some(home)
        ));
        assert!(!personal(&home.join("agent/profile"), Some(home)));
        assert!(!personal(&home.join("agent/profile"), None));
    }
}
