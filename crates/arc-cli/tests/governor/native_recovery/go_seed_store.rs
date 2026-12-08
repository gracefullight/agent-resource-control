//! Cross-process store for the Governor's offline Go seed (its GOCACHE tree).
//!
//! Why (test time, not correctness): the prewarm barrier in `governor.rs`
//! completes the seed before any daemon scenario takes the anchor, so its cold
//! `go test -c` sits on the binary's critical path. The tree only feeds Go's
//! content-addressed build cache, so a published copy is reused by later
//! processes and runs instead of being rebuilt in each one.
//!
//! Layout: `target/governor-go-seed/<key>/build` (the published GOCACHE) with
//! `<key>/complete` as the atomic completion marker, where the key digests the
//! fixture sources plus the toolchain identity and target platform. Locks are
//! std `File` locks on sibling files:
//! - `.lock` (exclusive) orders eviction, construction and publication;
//! - `<key>.users` (shared for a holder's lifetime) keeps eviction away from a
//!   tree a live process may still copy.
//!
//! A failed build publishes nothing and leaves no partial tree. Only one key
//! survives: other idle keys are evicted under the lock (hygiene: 500 MB under
//! target/ outside target/debug). Every acquisition writes one
//! `governor-seed action=<build|reuse> key=<k> pid=<p> elapsed_ms=<ms>` record
//! straight to the stderr handle, so passing runs leave the count in the log.
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    time::Instant,
};

/// The digest of length-prefixed parts plus the target platform.
pub(super) fn key(parts: &[&[u8]]) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    let platform = [
        std::env::consts::ARCH.as_bytes(),
        std::env::consts::OS.as_bytes(),
    ];
    for part in platform.into_iter().chain(parts.iter().copied()) {
        digest.update((part.len() as u64).to_le_bytes());
        digest.update(part);
    }
    digest.finalize()[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn open(path: &Path) -> File {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .unwrap_or_else(|error| panic!("Governor Go seed lock {}: {error}", path.display()))
}

fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// A published seed tree; the shared users lock lives as long as this value.
pub(super) struct Held {
    pub(super) build: PathBuf,
    pub(super) built: bool,
    _users: File,
}

pub(super) struct Store {
    root: PathBuf,
    /// Only the workspace store writes records, so stub stores in this
    /// binary's own tests never add to the runner's build/reuse count.
    trace: bool,
}

impl Store {
    pub(super) fn at(root: &Path) -> Self {
        fs::create_dir_all(root).unwrap();
        Self {
            root: root.canonicalize().unwrap(),
            trace: false,
        }
    }

    /// The workspace target, shared by normal and coverage runs of one tree.
    pub(super) fn workspace() -> Self {
        Self {
            trace: true,
            ..Self::at(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/governor-go-seed"))
        }
    }

    /// Return the published tree for `key`, building it at most once.
    /// `build` fills the given (fresh) GOCACHE directory or panics.
    pub(super) fn acquire(&self, key: &str, build: impl FnOnce(&Path)) -> Held {
        let start = Instant::now();
        let _lock = open(&self.root.join(".lock"));
        _lock
            .lock()
            .unwrap_or_else(|error| panic!("Governor Go seed lock: {error}"));
        self.evict(key);
        let users = open(&self.root.join(format!("{key}.users")));
        users.lock_shared().unwrap();
        let directory = self.root.join(key);
        let tree = directory.join("build");
        let marker = directory.join("complete");
        let built = !marker.is_file();
        if built {
            remove_tree(&directory).unwrap();
            fs::create_dir_all(&tree).unwrap();
            if let Err(panic) =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(&tree)))
            {
                // No partial tree is ever published or left behind.
                if let Err(error) = remove_tree(&directory) {
                    eprintln!("cannot remove partial Governor Go seed: {error}");
                }
                std::panic::resume_unwind(panic);
            }
            let staged = directory.join("complete.staged");
            fs::write(&staged, format!("{key}\n")).unwrap();
            fs::rename(staged, &marker).unwrap();
        }
        if self.trace {
            let record = format!(
                "governor-seed action={} key={key} pid={} elapsed_ms={}\n",
                if built { "build" } else { "reuse" },
                std::process::id(),
                start.elapsed().as_millis()
            );
            io::stderr()
                .lock()
                .write_all(record.as_bytes())
                .expect("write Governor Go seed record");
        }
        Held {
            build: tree,
            built,
            _users: users,
        }
    }

    /// Under `.lock`: remove every other key no live process holds.
    fn evict(&self, keep: &str) {
        for entry in fs::read_dir(&self.root).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == keep || !entry.file_type().unwrap().is_dir() {
                continue;
            }
            let users = self.root.join(format!("{name}.users"));
            let lock = open(&users);
            match lock.try_lock() {
                Ok(()) => {
                    remove_tree(&entry.path()).unwrap();
                    let _ = fs::remove_file(users);
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(error)) => panic!("Governor Go seed eviction: {error}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Barrier,
    };

    fn scratch() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "arc-governor-seed-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn stub(builds: &AtomicUsize) -> impl FnOnce(&Path) + '_ {
        move |tree| {
            builds.fetch_add(1, Ordering::SeqCst);
            fs::write(tree.join("entry"), b"stub").unwrap();
        }
    }

    #[test]
    fn governor_seed_store_builds_once_across_handles_and_reuses_the_published_tree() {
        let root = scratch();
        let builds = AtomicUsize::new(0);
        let barrier = Barrier::new(4);
        let held: Vec<Held> = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        // Each acquirer opens its own lock files, as a process does.
                        let store = Store::at(&root);
                        barrier.wait();
                        store.acquire("k1", stub(&builds))
                    })
                })
                .collect();
            jobs.into_iter().map(|job| job.join().unwrap()).collect()
        });
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        assert_eq!(held.iter().filter(|seed| seed.built).count(), 1);
        for seed in &held {
            assert_eq!(seed.build, held[0].build);
            assert_eq!(fs::read(seed.build.join("entry")).unwrap(), b"stub");
        }
        assert_eq!(
            fs::read_to_string(root.join("k1/complete")).unwrap(),
            "k1\n"
        );
        let later = Store::at(&root).acquire("k1", stub(&builds));
        assert!(!later.built);
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        drop((held, later));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn governor_seed_store_publishes_no_partial_tree_and_evicts_only_idle_keys() {
        let root = scratch();
        let store = Store::at(&root);
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            store.acquire("k1", |tree| {
                fs::write(tree.join("partial"), b"partial").unwrap();
                panic!("stub build failure");
            })
        }));
        assert!(failed.is_err());
        assert!(!root.join("k1").exists(), "no partial tree is left");
        let builds = AtomicUsize::new(0);
        let old = store.acquire("k1", stub(&builds));
        assert!(old.built, "the next user builds after a failure");
        let current = store.acquire("k2", stub(&builds));
        assert!(
            root.join("k1/build/entry").is_file(),
            "a key in use is kept"
        );
        drop(old);
        let again = store.acquire("k2", stub(&builds));
        assert!(!again.built);
        assert!(!root.join("k1").exists(), "the idle stale key is evicted");
        assert!(!root.join("k1.users").exists());
        assert_eq!(builds.load(Ordering::SeqCst), 2);
        drop((current, again));
        fs::remove_dir_all(root).unwrap();
    }
}
