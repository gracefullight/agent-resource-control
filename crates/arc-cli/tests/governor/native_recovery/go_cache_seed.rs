//! Private, offline Go build cache, published once in a cross-process store
//! (`go_seed_store.rs`) and copied into each project of this binary.
use super::{super::native, OwnedTree, GO_TEST};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    time::Duration,
};
#[path = "go_seed_store.rs"]
mod store;

static SEED: OnceLock<store::Held> = OnceLock::new();
/// The per-process build fixture (project, test binary, owner registry).
static BUILD_FIXTURE: OnceLock<PathBuf> = OnceLock::new();

extern "C" fn remove_seed() {
    if let Some(root) = BUILD_FIXTURE.get() {
        remove_or_fail(root);
    }
}

fn remove_or_fail(root: &Path) {
    if let Err(error) = fs::remove_dir_all(root) {
        if error.kind() != std::io::ErrorKind::NotFound {
            eprintln!("cannot remove Governor Go seed {}: {error}", root.display());
            // A C exit callback cannot unwind. Propagate failed cleanup as a
            // failed binary instead of silently leaving the fixture behind.
            unsafe { libc::_exit(1) };
        }
    }
}

/// Fixture sources (this file holds the build flags) plus the toolchain identity.
fn seed_key() -> String {
    let mut command = Command::new("go");
    command
        .args(["env", "GOVERSION", "GOROOT", "GOOS", "GOARCH"])
        .env("GOTOOLCHAIN", "local")
        .env("GOENV", "off")
        .env_remove("GOROOT")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let toolchain = native::OwnedChild::new(command.spawn().expect("installed Go toolchain"))
        .wait_with_output()
        .expect("Go toolchain identity watchdog");
    assert!(toolchain.status.success(), "go env: {toolchain:?}");
    store::key(&[
        include_bytes!("go_cache_seed.rs"),
        GO_TEST.as_bytes(),
        &toolchain.stdout,
    ])
}

fn seed() -> &'static store::Held {
    SEED.get_or_init(|| {
        store::Store::workspace().acquire(&seed_key(), |build| {
            prepare_seed(native::Fixture::with_binary(PathBuf::new()), build)
        })
    })
}

/// Fill `build` (a fresh GOCACHE) from a per-process project; on failure the
/// project is retained for diagnosis and the store removes `build`.
fn prepare_seed(fixture: native::Fixture, build: &Path) {
    let project = fixture.root.join("project");
    let cache = fixture.root.join("cache");
    fs::create_dir(&project).unwrap();
    for name in ["modules", "path", "tmp"] {
        fs::create_dir_all(cache.join(name)).unwrap();
    }
    fs::write(
        project.join("go.mod"),
        "module example.org/lineage\n\ngo 1.20\n",
    )
    .unwrap();
    fs::write(project.join("lineage_test.go"), GO_TEST).unwrap();
    let mut command = Command::new("go");
    command
        .args(["test", "-c", "-p", "2", "-o"])
        .arg(fixture.root.join("lineage.test"))
        .current_dir(project)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env(
            super::super::owned_tree::REGISTRY_ENV,
            fixture.root.join("seed-owners"),
        )
        .env("GOCACHE", build)
        .env("GOMODCACHE", cache.join("modules"))
        .env("GOPATH", cache.join("path"))
        .env("GOTMPDIR", cache.join("tmp"))
        .env("GOPROXY", "off")
        .env("GOSUMDB", "off")
        .env("GOTOOLCHAIN", "local")
        .env("GOENV", "off")
        .env("GOWORK", "off")
        .env("GOFLAGS", "")
        .env("GOVCS", "*:off")
        .env("GOTELEMETRY", "off")
        .env("GOMAXPROCS", "2")
        .env("CGO_ENABLED", "0")
        .env_remove("GOROOT")
        .env_remove("GOCACHEPROG")
        .env_remove("GOEXPERIMENT");
    // Nondeterminism cause (loaded governor runs: both Go tests failed on
    // "offline Governor Go preparation watchdog"): a fixed 180 s bound cut
    // off `go test -c` while it was still compiling on a saturated host. The
    // preparation watchdog (not a behavioural assertion) keeps its 180 s
    // floor and then fails only after 60 s with no progress (output or CPU
    // time of the build tree): never tighter than before, a real hang is
    // still reported, and a slow but progressing build is not cut off.
    let output = OwnedTree::spawn(command, &fixture.root)
        .wait_with_output_while_progressing(Duration::from_secs(180), Duration::from_secs(60))
        .expect("offline Governor Go preparation watchdog");
    assert!(
        output.status.success(),
        "offline Governor Go preparation: {output:?}"
    );
    BUILD_FIXTURE.set(fixture.root.clone()).unwrap();
    assert_eq!(unsafe { libc::atexit(remove_seed) }, 0);
}

pub(super) fn prepare() {
    let _ = seed();
}

fn copy_tree(source: &Path, destination: &Path) {
    fs::create_dir(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            assert!(
                kind.is_file(),
                "unexpected Go cache entry: {:?}",
                entry.path()
            );
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub(super) fn copy_to(project: &Path) {
    copy_tree(&seed().build, &project.join("cache/build"));
}

static TEST_CLEANUP_ROOT: OnceLock<PathBuf> = OnceLock::new();
extern "C" fn test_remove_seed() {
    remove_or_fail(TEST_CLEANUP_ROOT.get().unwrap());
}

#[test]
fn seed_cleanup_worker() {
    let Some(mode) = std::env::var_os("ARC_GO_SEED_CLEANUP_TEST") else {
        return;
    };
    let path = PathBuf::from(std::env::var_os("ARC_GO_SEED_PATH").unwrap());
    if mode == "preparation-fails" {
        let fixture = native::Fixture::with_binary(PathBuf::new());
        fs::write(&path, fixture.root.to_str().unwrap()).unwrap();
        let build = fixture.root.join("build");
        assert!(std::panic::catch_unwind(|| prepare_seed(fixture, &build)).is_err());
    } else {
        TEST_CLEANUP_ROOT.set(path).unwrap();
        assert_eq!(unsafe { libc::atexit(test_remove_seed) }, 0);
    }
}

#[test]
fn seed_preparation_failure_is_retained_and_cleanup_failure_fails_the_binary() {
    let fixture = native::Fixture::with_binary(PathBuf::new());
    let empty_path = fixture.root.join("empty-path");
    fs::create_dir(&empty_path).unwrap();
    for mode in ["success", "preparation-fails", "cleanup-fails"] {
        let path = fixture.root.join(mode);
        match mode {
            "success" => fs::create_dir(&path).unwrap(),
            "cleanup-fails" => fs::write(&path, "not a directory").unwrap(),
            _ => (),
        }
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "native_recovery::native_environment::go_cache_seed::seed_cleanup_worker",
                "--nocapture",
            ])
            .env("ARC_GO_SEED_CLEANUP_TEST", mode)
            .env("ARC_GO_SEED_PATH", &path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if mode == "preparation-fails" {
            command.env("PATH", &empty_path);
        }
        let result = native::OwnedChild::new(command.spawn().unwrap())
            .wait_with_output()
            .expect("Go seed cleanup worker watchdog");
        match mode {
            "success" => {
                assert!(result.status.success(), "{result:?}");
                assert!(!path.exists());
            }
            "preparation-fails" => {
                assert!(result.status.success(), "{result:?}");
                let root = PathBuf::from(fs::read_to_string(path).unwrap());
                assert!(root.join("project/go.mod").is_file());
                fs::remove_dir_all(root).unwrap();
            }
            "cleanup-fails" => {
                assert!(!result.status.success(), "{result:?}");
                assert!(String::from_utf8_lossy(&result.stderr)
                    .contains("cannot remove Governor Go seed"));
                assert!(path.is_file());
                fs::remove_file(path).unwrap();
            }
            _ => unreachable!(),
        }
    }
}
