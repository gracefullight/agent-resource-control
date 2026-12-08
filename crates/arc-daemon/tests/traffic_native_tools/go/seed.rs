//! The Go standard-library build seed, built once per workspace run in the
//! cross-process seed cache and cloned privately into every case.
use super::{
    super::{seed_cache, writable_cache, write},
    projects::{isolate, output},
};
use std::{
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

const GO_MOD: &str = "module example.org/arc-fixture-seed\n\ngo 1.20\n";
const SEED_TEST: &str = r#"package seed
import (_ "encoding/json"; _ "fmt"; _ "io"; _ "os"; _ "os/exec"; _ "path/filepath"; _ "strconv"; _ "syscall"; "testing")
func TestSeed(t *testing.T) {}
"#;
#[cfg(test)]
pub(super) static SEED_ACQUISITIONS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub(super) struct Seed {
    pub key: String,
    /// The immutable GOCACHE tree every case clones.
    pub build: PathBuf,
}

/// Acquire (build or reuse) the seed once per process, before any case clone.
pub(super) fn prepared(go: &Path, version: &str, go_sha256: &str) -> &'static Seed {
    static SEED: OnceLock<Seed> = OnceLock::new();
    SEED.get_or_init(|| {
        let key = seed_cache::key(&[
            include_str!("seed.rs").as_bytes(),
            include_str!("projects.rs").as_bytes(),
            version.as_bytes(),
            go_sha256.as_bytes(),
        ]);
        let tree = seed_cache::hold("go", &key, "seed", |tree| build(tree, go));
        #[cfg(test)]
        SEED_ACQUISITIONS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Seed {
            key,
            build: tree.join("build-seed"),
        }
    })
}

fn build(tree: &Path, go: &Path) {
    let scratch = tree.join("scratch");
    for name in ["build", "modules", "path", "tmp"] {
        writable_cache(&scratch.join(name));
    }
    let project = tree.join("seed-project");
    fs::create_dir_all(&project).unwrap();
    write(&project.join("go.mod"), GO_MOD);
    write(&project.join("seed_test.go"), SEED_TEST);
    let mut command = Command::new(go);
    command
        .args(["test", "-p=2", "-count=1", "."])
        .current_dir(&project);
    isolate(&scratch, &mut command);
    output(&mut command);
    // Go build-cache entries are content addressed, so the tree moves intact.
    fs::rename(scratch.join("build"), tree.join("build-seed")).unwrap();
    fs::remove_dir_all(project).unwrap();
    fs::remove_dir_all(scratch).unwrap();
}

pub(super) fn snapshot_build(source: &Path, destination: &Path) {
    assert!(!destination.exists(), "case build cache must be new");
    // Clone the entire immutable tree in one APFS operation. The new tree
    // has private inodes and keeps compiler mtimes. Other filesystems use cp.
    let src = std::ffi::CString::new(source.as_os_str().as_bytes()).unwrap();
    let dst = std::ffi::CString::new(destination.as_os_str().as_bytes()).unwrap();
    if unsafe { libc::clonefile(src.as_ptr(), dst.as_ptr(), 0) } == 0 {
        return;
    }
    let error = std::io::Error::last_os_error();
    assert!(
        matches!(
            error.raw_os_error(),
            Some(libc::ENOTSUP | libc::EXDEV | libc::ENOSYS)
        ),
        "clone Go fixture: {error}"
    );
    let mut command = Command::new("/bin/cp");
    command.arg("-cR").arg(source).arg(destination);
    let result = super::owned::fixture_output(&mut command).unwrap();
    assert!(
        result.status.success(),
        "cannot copy Go build seed: {result:?}"
    );
}
