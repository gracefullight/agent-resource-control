use super::{remove_with, vault, Hooks, Prepared, Removal};
use crate::sweep::project::identity::{GroupIdentity, Node, VERSION};
use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime},
};

#[path = "../../../tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../../tests/support/instrumentation.rs"]
mod instrumentation;

/// No freshness bound: every file counts as judged inactive.
const ANY_MTIME: u64 = u64::MAX;

fn inert() -> io::Result<()> {
    Ok(())
}

/// Remove `identity` with only a start barrier.
fn remove_at_barrier(
    identity: &GroupIdentity,
    barrier: &mut dyn FnMut() -> io::Result<()>,
) -> Removal {
    check_removal(identity, ANY_MTIME, barrier, &mut inert, &mut inert)
}

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

/// Capture once, decide on that capture's newest `mtime` (as revalidation
/// does against the inactivity cutoff `newest`), then remove.
fn check_removal(
    identity: &GroupIdentity,
    newest: u64,
    barrier: &mut dyn FnMut() -> io::Result<()>,
    detach: &mut dyn FnMut() -> io::Result<()>,
    purge: &mut dyn FnMut() -> io::Result<()>,
) -> Removal {
    with_hooks(
        identity,
        newest,
        Hooks {
            before_start: &mut inert,
            barrier,
            before_detach: detach,
            before_purge: purge,
            after_listing: &mut || {},
            after_checks: &mut inert,
        },
    )
}

fn with_hooks(identity: &GroupIdentity, newest: u64, hooks: Hooks<'_>) -> Removal {
    match Prepared::capture(identity.clone(), deadline()) {
        Ok(prepared) if prepared.tree_facts().newest_mtime_ms <= newest => {
            remove_with(prepared, hooks)
        }
        _ => Removal::Changed(0),
    }
}

static SEQ: AtomicU64 = AtomicU64::new(0);

/// A temporary fixture directory and its private staging anchor, both
/// removed on drop on every exit path.
struct TempDir(PathBuf, PathBuf);
impl TempDir {
    fn new(label: &str) -> Self {
        let unique = format!(
            "arc-remove-{}-{label}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(&unique);
        fs::create_dir_all(&path).unwrap();
        let root = fs::canonicalize(path).unwrap().join("registered");
        fs::create_dir(&root).unwrap();
        // Keep the simulated ARC data directory outside the OS temporary
        // tree and outside the fixture's movable ancestor chain.
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&target).unwrap();
        let anchor = fs::canonicalize(target).unwrap().join(unique);
        fs::DirBuilder::new().mode(0o700).create(&anchor).unwrap();
        Self(root, anchor)
    }

    /// Stage this fixture's removals in its own anchor on this thread.
    fn stage_here(&self) {
        vault::TEST_ANCHOR.with(|anchor| *anchor.borrow_mut() = Some(self.1.clone()));
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        vault::TEST_ANCHOR.with(|anchor| {
            let mut anchor = anchor.borrow_mut();
            if anchor.as_ref() == Some(&self.1) {
                *anchor = None;
            }
        });
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
        let _ = fs::remove_dir_all(&self.1);
    }
}

fn node(path: &Path) -> Node {
    let metadata = fs::symlink_metadata(path).unwrap();
    Node {
        path: path.to_str().unwrap().to_owned(),
        device: metadata.dev(),
        inode: metadata.ino(),
    }
}

/// A root holding one member `target`, recorded at its current identity.
fn candidate(dir: &TempDir) -> (GroupIdentity, PathBuf) {
    dir.stage_here();
    let member = dir.0.join("target");
    fs::create_dir_all(&member).unwrap();
    let identity = GroupIdentity {
        version: VERSION,
        root: node(&dir.0),
        repository: dir.0.to_str().unwrap().to_owned(),
        members: vec![node(&member)],
    };
    (identity, member)
}

fn ino(path: &Path) -> u64 {
    fs::symlink_metadata(path).unwrap().ino()
}

#[test]
fn a_file_replaced_while_the_start_barrier_waits_survives() {
    let dir = TempDir::new("file");
    let (identity, member) = candidate(&dir);
    let file = member.join("artifact.o");
    fs::write(&file, b"original").unwrap();
    let original = ino(&file);
    // Keep the original inode alive so the replacement cannot reuse it.
    let keep = dir.0.join("original-link");
    fs::hard_link(&file, &keep).unwrap();
    let mut reached = 0;
    let removal = remove_at_barrier(&identity, &mut || -> io::Result<()> {
        reached += 1;
        fs::remove_file(&file)?;
        fs::write(&file, b"replacement")
    });
    assert_eq!(reached, 1);
    assert_eq!(removal, Removal::Changed(0));
    assert_ne!(ino(&file), original);
    assert_eq!(fs::read(&file).unwrap(), b"replacement");
    assert!(member.is_dir());
}

#[test]
fn an_empty_member_replaced_while_the_start_barrier_waits_survives() {
    let dir = TempDir::new("empty");
    let (identity, member) = candidate(&dir);
    // Keep the original directory alive elsewhere so its inode is not reused.
    let moved = dir.0.join("moved");
    let mut reached = 0;
    let removal = remove_at_barrier(&identity, &mut || -> io::Result<()> {
        reached += 1;
        fs::rename(&member, &moved)?;
        fs::create_dir(&member)
    });
    assert_eq!(reached, 1);
    assert_eq!(removal, Removal::Changed(0));
    assert!(member.is_dir() && moved.is_dir());
    assert_ne!(ino(&member), identity.members[0].inode);
}

#[test]
fn a_nonempty_member_moved_outside_the_root_at_the_start_barrier_survives() {
    let dir = TempDir::new("member-source");
    let outside = TempDir::new("member-destination");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"original").unwrap();
    let moved = outside.0.join("target");
    let mut reached = 0;
    let removal = remove_at_barrier(&identity, &mut || {
        reached += 1;
        fs::rename(&member, &moved)
    });
    assert_eq!(reached, 1);
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(fs::read(moved.join("artifact.o")).unwrap(), b"original");
}

#[test]
fn a_nested_unlink_parent_moved_outside_the_root_at_the_start_barrier_survives() {
    let dir = TempDir::new("nested-source");
    let outside = TempDir::new("nested-destination");
    let (identity, member) = candidate(&dir);
    let parent = member.join("nested");
    fs::create_dir(&parent).unwrap();
    fs::write(parent.join("artifact.o"), b"original").unwrap();
    let moved = outside.0.join("nested");
    let removal = remove_at_barrier(&identity, &mut || fs::rename(&parent, &moved));
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(fs::read(moved.join("artifact.o")).unwrap(), b"original");
}

#[test]
fn the_registered_root_moved_at_the_start_barrier_survives() {
    let dir = TempDir::new("root-source");
    let outside = TempDir::new("root-destination");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"original").unwrap();
    let moved = outside.0.join("root");
    let removal = remove_at_barrier(&identity, &mut || {
        fs::rename(&dir.0, &moved)?;
        fs::create_dir(&dir.0)
    });
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(
        fs::read(moved.join("target/artifact.o")).unwrap(),
        b"original"
    );
}

#[test]
fn an_unchanged_member_is_removed_after_one_barrier_wait() {
    let dir = TempDir::new("same");
    let (identity, member) = candidate(&dir);
    fs::create_dir_all(member.join("nested")).unwrap();
    fs::write(member.join("nested/a.o"), b"a").unwrap();
    fs::write(member.join("b.o"), b"b").unwrap();
    let mut reached = 0;
    let removal = remove_at_barrier(&identity, &mut || -> io::Result<()> {
        reached += 1;
        Ok(())
    });
    assert_eq!(reached, 1);
    assert!(matches!(removal, Removal::Removed(_)), "{removal:?}");
    assert!(!member.exists());
}

/// SWP-027 item 5: the scan never opened an unreadable file, and removal
/// cannot open it for events either. With no write bit no one can start
/// writing it, so it is removed with its member. A file that can still be
/// written but not watched keeps its member.
#[test]
fn an_unreadable_file_without_write_bits_is_removed_and_a_writable_one_is_kept() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));
    let dir = TempDir::new("unreadable");
    let (identity, member) = candidate(&dir);
    let secret = member.join("secret.bin");
    fs::write(&secret, b"secret").unwrap();
    mode(&secret, 0o000).unwrap();
    let removal = remove_at_barrier(&identity, &mut inert);
    assert!(matches!(removal, Removal::Removed(_)), "{removal:?}");
    assert!(!member.exists());

    let dir = TempDir::new("write-only");
    let (identity, member) = candidate(&dir);
    let log = member.join("log");
    fs::write(&log, b"log").unwrap();
    mode(&log, 0o200).unwrap();
    let removal = remove_at_barrier(&identity, &mut inert);
    assert!(!matches!(removal, Removal::Removed(_)), "{removal:?}");
    mode(&log, 0o600).unwrap();
    assert_eq!(fs::read(&log).unwrap(), b"log");
}

/// A file whose content and `mtime` are 40 days old; returns that `mtime`.
fn stale_file(path: &Path, bytes: &[u8]) -> u64 {
    fs::write(path, bytes).unwrap();
    let old = SystemTime::now() - Duration::from_secs(40 * 24 * 60 * 60);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let metadata = fs::symlink_metadata(path).unwrap();
    u64::try_from(metadata.mtime()).unwrap() * 1000
        + u64::try_from(metadata.mtime_nsec()).unwrap() / 1_000_000
}

fn age_dir(path: &Path) {
    let old = SystemTime::now() - Duration::from_secs(41 * 24 * 60 * 60);
    fs::File::open(path).unwrap().set_modified(old).unwrap();
}

/// The sorted names in `dir`; a stray staging directory would show here.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_nonempty_parent_moved_outside_the_root_after_the_chain_check_survives() {
    let dir = TempDir::new("detach-source");
    let outside = TempDir::new("detach-destination");
    let (identity, member) = candidate(&dir);
    let parent = member.join("nested");
    fs::create_dir(&parent).unwrap();
    fs::write(parent.join("artifact.o"), b"original").unwrap();
    let moved = outside.0.join("nested");
    let mut detaches = 0;
    let removal = check_removal(
        &identity,
        ANY_MTIME,
        &mut inert,
        &mut || {
            detaches += 1;
            // The chain and the entry were just checked; move the parent out now.
            fs::rename(&parent, &moved)
        },
        &mut inert,
    );
    assert_eq!(detaches, 1);
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(fs::read(moved.join("artifact.o")).unwrap(), b"original");
    assert_eq!(entries(&moved), ["artifact.o"]);
    assert!(entries(&member).is_empty(), "{:?}", entries(&member));
}

#[test]
fn a_stale_file_rewritten_in_place_at_the_start_barrier_survives() {
    let dir = TempDir::new("rewrite-barrier");
    let (identity, member) = candidate(&dir);
    let file = member.join("artifact.o");
    let newest = stale_file(&file, b"original");
    age_dir(&member);
    let original = ino(&file);
    let mut reached = 0;
    let removal = check_removal(
        &identity,
        newest,
        &mut || {
            reached += 1;
            fs::write(&file, b"rewritten")
        },
        &mut inert,
        &mut inert,
    );
    assert_eq!(reached, 1);
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(ino(&file), original);
    assert_eq!(fs::read(&file).unwrap(), b"rewritten");
    assert_eq!(entries(&member), ["artifact.o"]);
}

#[test]
fn a_stale_file_rewritten_in_place_after_the_checks_is_renamed_back() {
    let dir = TempDir::new("rewrite-detach");
    let (identity, member) = candidate(&dir);
    let file = member.join("artifact.o");
    let newest = stale_file(&file, b"original");
    age_dir(&member);
    let removal = check_removal(
        &identity,
        newest,
        &mut inert,
        &mut || fs::write(&file, b"rewritten"),
        &mut inert,
    );
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(fs::read(&file).unwrap(), b"rewritten");
    assert_eq!(entries(&member), ["artifact.o"]);
}

#[test]
fn a_file_newer_than_the_revalidated_mtime_is_kept() {
    let dir = TempDir::new("newer");
    let (identity, member) = candidate(&dir);
    let file = member.join("artifact.o");
    let newest = stale_file(&file, b"original");
    age_dir(&member);
    let removal = check_removal(&identity, newest - 1, &mut inert, &mut inert, &mut inert);
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(fs::read(&file).unwrap(), b"original");
}

#[test]
fn stale_files_within_the_revalidated_mtime_are_removed_through_staging() {
    let dir = TempDir::new("stale");
    let (identity, member) = candidate(&dir);
    fs::create_dir(member.join("nested")).unwrap();
    let a = stale_file(&member.join("nested/a.o"), b"a");
    let b = stale_file(&member.join("b.o"), b"b");
    age_dir(&member.join("nested"));
    age_dir(&member);
    let mut detaches = 0;
    let removal = check_removal(
        &identity,
        a.max(b),
        &mut inert,
        &mut || {
            detaches += 1;
            Ok(())
        },
        &mut inert,
    );
    assert!(matches!(removal, Removal::Removed(_)), "{removal:?}");
    assert_eq!(detaches, 1, "the complete member was detached together");
    assert_eq!(entries(dir.0.parent().unwrap()), ["registered"]);
    assert!(entries(&dir.1).is_empty(), "{:?}", entries(&dir.1));
    assert!(!member.exists());
    assert_eq!(entries(&dir.0), Vec::<String>::new());
}

#[cfg(target_os = "macos")]
#[path = "remove_child_tests.rs"]
mod children;
#[cfg(target_os = "macos")]
#[path = "remove_escape_tests.rs"]
mod escapes;
#[path = "remove_guard_tests.rs"]
mod guards;
#[cfg(target_os = "macos")]
#[path = "remove_hold_tests.rs"]
mod holds;
#[path = "remove_race_tests.rs"]
mod races;
