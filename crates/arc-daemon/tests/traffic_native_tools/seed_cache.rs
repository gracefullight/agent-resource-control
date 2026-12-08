//! Cross-process native seed cache shared by the daemon and desktop binaries.
//!
//! Layout: `target/traffic-native-tools/seed-cache/<family>/<key>/<member>`,
//! where the key digests the fixture sources and the toolchain identity. A
//! member tree is built at its final absolute path (SwiftPM and CMake record
//! absolute paths) and published by an atomic `<member>.complete` rename.
//! Locks are std `File` locks on sibling files:
//! - `<family>/.lock` (exclusive, short) orders eviction, user registration and
//!   run-scoped removal;
//! - `<key>/<member>.build` (exclusive) admits one builder per member;
//! - `<key>/<member>.users` (shared while a process uses the member) keeps
//!   eviction and removal away from a tree in use;
//! - `<key>/<member>.lease` (exclusive per lease) is the per-slot Swift lease.
//!
//! Every real build writes one `native-seed family=<f> action=build
//! key=<digest>:<member> pid=<pid>` record and every reuse one with
//! `action=reuse`, through the timing writer, so the runner log counts builds
//! across both binaries.
//!
//! Hygiene (500 MB under target/ outside target/debug): only one key per family
//! survives eviction, and a key is removed once both consumers (the daemon and
//! the desktop `traffic_native_tools` binaries) of the same workspace run (the
//! same parent `cargo` process) have released it, or at once when that parent
//! cannot run the other binary (`run_scope`). Each seed tree is therefore built
//! once per workspace run and leaves nothing behind after it.
mod run_scope;

use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
};

/// Both binaries that compile this suite; a run's key is removed after both.
pub const CONSUMERS: [&str; 2] = ["daemon", "desktop"];
static RETAIN: AtomicBool = AtomicBool::new(false);
static HELD: Mutex<Vec<(Cache, Seed)>> = Mutex::new(Vec::new());

pub fn consumer() -> &'static str {
    if cfg!(arc_desktop_suite_host) {
        "desktop"
    } else {
        "daemon"
    }
}

/// The fixture source digest plus toolchain identity and target platform.
pub fn key(parts: &[&[u8]]) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    for part in [
        std::env::consts::ARCH.as_bytes(),
        std::env::consts::OS.as_bytes(),
    ]
    .into_iter()
    .chain(parts.iter().copied())
    {
        digest.update((part.len() as u64).to_le_bytes());
        digest.update(part);
    }
    let mut hex = String::new();
    for byte in &digest.finalize()[..12] {
        std::fmt::Write::write_fmt(&mut hex, format_args!("{byte:02x}")).unwrap();
    }
    hex
}

/// The parent process (the `cargo test` invocation) identifies one workspace run.
fn run_id() -> String {
    let parent = unsafe { libc::getppid() } as u32;
    match arc_core::process_identity::ProcessIdentity::capture(parent) {
        Ok(identity) => format!("{}-{}", identity.pid, identity.start_token)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("_"),
        Err(_) => format!("{parent}-unidentified"),
    }
}

fn open(path: &Path) -> File {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .unwrap_or_else(|error| panic!("native seed lock {}: {error}", path.display()))
}

fn exclusive(path: &Path) -> File {
    let file = open(path);
    file.lock()
        .unwrap_or_else(|error| panic!("native seed lock {}: {error}", path.display()));
    file
}

/// Take an exclusive lock now, or report that another holder has it.
fn try_exclusive(path: &Path) -> Option<File> {
    let file = open(path);
    match file.try_lock() {
        Ok(()) => Some(file),
        Err(TryLockError::WouldBlock) => None,
        Err(TryLockError::Error(error)) => panic!("native seed lock {}: {error}", path.display()),
    }
}

fn sibling(tree: &Path, suffix: &str) -> PathBuf {
    let name = tree.file_name().unwrap().to_str().unwrap();
    tree.with_file_name(format!("{name}.{suffix}"))
}

/// The per-slot lease file of a cached member tree.
pub fn lease_path(tree: &Path) -> PathBuf {
    sibling(tree, "lease")
}

/// A member left dirty by a failed lease is rebuilt by its next user.
pub fn invalidate(tree: &Path) {
    match fs::remove_file(sibling(tree, "complete")) {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (),
        Err(error) => eprintln!("cannot invalidate native seed {}: {error}", tree.display()),
    }
}

/// Keep the cache for diagnostics when a failure could not be preserved.
pub fn retain() {
    RETAIN.store(true, Ordering::SeqCst);
}

pub struct Seed {
    pub path: PathBuf,
    pub built: bool,
    key: String,
    _users: File,
}

pub struct Cache {
    root: PathBuf,
    run: String,
    consumer: String,
    /// No other consumer follows in this run, so release removes the key.
    alone: bool,
}

impl Cache {
    pub fn family(family: &str) -> Self {
        Self {
            alone: !run_scope::peer_follows(run_scope::peer_package()),
            ..Self::at(
                &super::root()
                    .join("target/traffic-native-tools/seed-cache")
                    .join(family),
                &run_id(),
                consumer(),
            )
        }
    }

    pub fn at(root: &Path, run: &str, consumer: &str) -> Self {
        fs::create_dir_all(root).unwrap();
        Self {
            root: root.canonicalize().unwrap(),
            run: run.to_owned(),
            consumer: consumer.to_owned(),
            alone: false,
        }
    }

    fn family_name(&self) -> &str {
        self.root.file_name().unwrap().to_str().unwrap()
    }

    /// Return the published member tree, building it at most once per key.
    pub fn acquire(&self, key: &str, member: &str, build: impl FnOnce(&Path)) -> Seed {
        let directory = self.root.join(key);
        let tree = directory.join(member);
        let family = exclusive(&self.root.join(".lock"));
        self.evict(key);
        fs::create_dir_all(&directory).unwrap();
        let users = open(&sibling(&tree, "users"));
        users.lock_shared().unwrap();
        let mut consumers = OpenOptions::new()
            .create(true)
            .append(true)
            .open(directory.join("consumers"))
            .unwrap();
        consumers
            .write_all(format!("{} {}\n", self.run, self.consumer).as_bytes())
            .unwrap();
        drop(family);
        let _builder = exclusive(&sibling(&tree, "build"));
        let marker = sibling(&tree, "complete");
        let built = !marker.is_file();
        if built {
            remove_tree(&tree).unwrap();
            if let Err(panic) =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(&tree)))
            {
                // No partial tree is ever published or left behind.
                if let Err(error) = remove_tree(&tree) {
                    eprintln!(
                        "cannot remove partial native seed {}: {error}",
                        tree.display()
                    );
                }
                std::panic::resume_unwind(panic);
            }
            let count = self.builds(key, member) + 1;
            fs::write(sibling(&tree, "builds"), count.to_string()).unwrap();
            let staged = sibling(&tree, "complete-staged");
            fs::write(&staged, format!("{key}\n")).unwrap();
            fs::rename(staged, &marker).unwrap();
        }
        let action = if built {
            "action=build"
        } else {
            "action=reuse"
        };
        super::timing::seed(self.family_name(), action, &format!("{key}:{member}"));
        Seed {
            path: tree,
            built,
            key: key.to_owned(),
            _users: users,
        }
    }

    /// Completed builds recorded for one member of one key, across processes.
    pub fn builds(&self, key: &str, member: &str) -> u64 {
        fs::read_to_string(sibling(&self.root.join(key).join(member), "builds"))
            .map(|count| count.trim().parse().unwrap())
            .unwrap_or(0)
    }

    /// Under the family lock: remove every other key no process is using.
    fn evict(&self, keep: &str) {
        for entry in fs::read_dir(&self.root).unwrap() {
            let entry = entry.unwrap();
            if entry.file_name() == keep || !entry.file_type().unwrap().is_dir() {
                continue;
            }
            if let Some(_users) = idle(&entry.path()) {
                remove_tree(&entry.path()).unwrap();
            }
        }
    }

    /// Release this process's seeds of `key`. Remove the key once every
    /// consumer of this run has released it and no process still uses it.
    pub fn finish(&self, key: &str, seeds: Vec<Seed>) -> bool {
        drop(seeds);
        let _family = exclusive(&self.root.join(".lock"));
        let directory = self.root.join(key);
        if RETAIN.load(Ordering::SeqCst) || !directory.is_dir() {
            return false;
        }
        let finished: BTreeSet<_> = fs::read_to_string(directory.join("consumers"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.split_once(' '))
            .filter(|(run, _)| *run == self.run)
            .map(|(_, consumer)| consumer.to_owned())
            .collect();
        if !self.alone && !CONSUMERS.iter().all(|name| finished.contains(*name)) {
            return false;
        }
        match idle(&directory) {
            Some(_users) => {
                remove_tree(&directory).unwrap();
                true
            }
            None => false,
        }
    }
}

/// Exclusive locks on every member's users file, or none if one is in use.
fn idle(directory: &Path) -> Option<Vec<File>> {
    let mut locks = Vec::new();
    for entry in fs::read_dir(directory).ok()? {
        let path = entry.ok()?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "users")
        {
            locks.push(try_exclusive(&path)?);
        }
    }
    Some(locks)
}

fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Acquire a production member and keep it until process exit, when the
/// run-scoped removal above runs.
pub fn hold(family: &str, key: &str, member: &str, build: impl FnOnce(&Path)) -> PathBuf {
    static EXIT: OnceLock<()> = OnceLock::new();
    EXIT.get_or_init(|| assert_eq!(unsafe { libc::atexit(release_held) }, 0));
    let cache = Cache::family(family);
    let seed = cache.acquire(key, member, build);
    let path = seed.path.clone();
    HELD.lock()
        .unwrap_or_else(|error| error.into_inner())
        .push((cache, seed));
    path
}

/// Completed builds of a held production member, for exact count assertions.
pub fn builds(family: &str, key: &str, member: &str) -> u64 {
    Cache::family(family).builds(key, member)
}

extern "C" fn release_held() {
    let result = std::panic::catch_unwind(|| {
        let held = std::mem::take(&mut *HELD.lock().unwrap_or_else(|error| error.into_inner()));
        let mut groups: Vec<(Cache, Vec<Seed>)> = Vec::new();
        for (cache, seed) in held {
            match groups
                .iter_mut()
                .find(|(other, seeds)| other.root == cache.root && seeds[0].key == seed.key)
            {
                Some((_, seeds)) => seeds.push(seed),
                None => groups.push((cache, vec![seed])),
            }
        }
        for (cache, seeds) in groups {
            let key = seeds[0].key.clone();
            cache.finish(&key, seeds);
        }
    });
    if result.is_err() {
        // A successful test process must not hide a retained seed tree.
        eprintln!("cannot release the native seed cache");
        unsafe { libc::_exit(1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, Barrier};

    fn scratch() -> PathBuf {
        std::env::temp_dir()
            .join(format!(
                "arc-seed-cache-{}",
                arc_core::process_identity::random_job_id().unwrap()
            ))
            .join("stub")
    }

    fn stub(builds: &AtomicUsize) -> impl FnOnce(&Path) + '_ {
        move |tree| {
            builds.fetch_add(1, Ordering::SeqCst);
            fs::create_dir_all(tree).unwrap();
            fs::write(tree.join("product"), b"stub").unwrap();
        }
    }

    #[cfg_attr(not(arc_desktop_suite_host), test)]
    fn concurrent_acquirers_build_once_and_reuse_the_published_tree() {
        let root = scratch();
        let builds = AtomicUsize::new(0);
        let barrier = Barrier::new(4);
        let seeds: Vec<_> = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        // Each acquirer opens its own lock files, as a process does.
                        let cache = Cache::at(&root, "run", "daemon");
                        barrier.wait();
                        cache.acquire("k1", "seed", stub(&builds))
                    })
                })
                .collect();
            jobs.into_iter().map(|job| job.join().unwrap()).collect()
        });
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        assert_eq!(seeds.iter().filter(|seed| seed.built).count(), 1);
        assert_eq!(Cache::at(&root, "run", "daemon").builds("k1", "seed"), 1);
        for seed in &seeds {
            assert_eq!(seed.path, seeds[0].path);
            assert_eq!(fs::read(seed.path.join("product")).unwrap(), b"stub");
        }
        let later = Cache::at(&root, "later", "desktop").acquire("k1", "seed", stub(&builds));
        assert!(!later.built);
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        drop((seeds, later));
        fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    #[cfg_attr(not(arc_desktop_suite_host), test)]
    fn stale_key_is_evicted_only_after_its_last_user_releases_it() {
        let root = scratch();
        let builds = AtomicUsize::new(0);
        let old = Cache::at(&root, "run", "daemon").acquire("old", "seed", stub(&builds));
        let current = Cache::at(&root, "run", "daemon");
        let first = current.acquire("new", "seed", stub(&builds));
        assert!(
            root.join("old/seed/product").is_file(),
            "an in-use key stays"
        );
        drop(old);
        let second = current.acquire("new", "seed", stub(&builds));
        assert!(!root.join("old").exists(), "the idle stale key is evicted");
        assert!(!second.built);
        assert_eq!(builds.load(Ordering::SeqCst), 2);
        drop((first, second));
        fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    #[cfg_attr(not(arc_desktop_suite_host), test)]
    fn failed_build_publishes_nothing_and_the_next_user_builds() {
        let root = scratch();
        let cache = Cache::at(&root, "run", "daemon");
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cache.acquire("k1", "seed", |tree| {
                fs::create_dir_all(tree).unwrap();
                fs::write(tree.join("partial"), b"partial").unwrap();
                panic!("stub build failure");
            })
        }));
        assert!(failed.is_err());
        assert!(!root.join("k1/seed").exists());
        assert!(!root.join("k1/seed.complete").exists());
        assert_eq!(cache.builds("k1", "seed"), 0);
        let builds = AtomicUsize::new(0);
        let seed = cache.acquire("k1", "seed", stub(&builds));
        assert!(seed.built);
        assert_eq!(cache.builds("k1", "seed"), 1);
        invalidate(&seed.path);
        let rebuilt = cache.acquire("k1", "seed", stub(&builds));
        assert!(rebuilt.built, "an invalidated member is rebuilt");
        assert_eq!(cache.builds("k1", "seed"), 2);
        drop((seed, rebuilt));
        fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    #[cfg_attr(not(arc_desktop_suite_host), test)]
    fn key_is_removed_after_both_consumers_of_one_run_release_it() {
        let root = scratch();
        let builds = AtomicUsize::new(0);
        let daemon = Cache::at(&root, "run-a", "daemon");
        let desktop = Cache::at(&root, "run-a", "desktop");
        let other_run = Cache::at(&root, "run-b", "desktop");
        let seed = daemon.acquire("k1", "seed", stub(&builds));
        assert!(
            !daemon.finish("k1", vec![seed]),
            "the desktop binary still follows"
        );
        let seed = other_run.acquire("k1", "seed", stub(&builds));
        assert!(
            !other_run.finish("k1", vec![seed]),
            "another run does not count"
        );
        let held = desktop.acquire("k1", "seed", stub(&builds));
        let busy = daemon.acquire("k1", "seed", stub(&builds));
        assert!(!busy.built && !held.built);
        assert!(
            !desktop.finish("k1", vec![held]),
            "a live user keeps the key"
        );
        assert!(daemon.finish("k1", vec![busy]));
        assert!(!root.join("k1").exists());
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }
}
