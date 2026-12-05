//! The synthetic interface library, compiled once per test process and copied
//! to each fixture as its own private file.
//!
//! Every fixture still preloads a library at its own path inside its own
//! directory, so fixtures never share a loaded file and each fixture's cleanup
//! removes its copy. Only the compiler run is shared: the bytes come from the
//! one checked-in source, and recompiling them for each fixture produced the
//! same library at the cost of one `cc` process per fixture.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

/// The checked-in synthetic interface inventory.
pub const SOURCE: &str = include_str!("../managed_exec/capture_integration/interfaces.c");

/// Copy the process-wide compiled library to `destination` (a fixture-owned
/// path) and return it. The first caller compiles it with the same cleared
/// environment the per-fixture compile used, waiting through `run` (the
/// caller's watchdog-guarded child runner); a failed compile panics with the
/// compiler output.
pub fn private_copy(
    destination: &Path,
    run: impl FnOnce(&mut Command) -> std::process::Output,
) -> PathBuf {
    static COMPILED: OnceLock<PathBuf> = OnceLock::new();
    let compiled = COMPILED.get_or_init(|| compile(run));
    fs::copy(compiled, destination).unwrap_or_else(|error| {
        panic!(
            "copy fixture interface library to {}: {error}",
            destination.display()
        )
    });
    destination.to_owned()
}

/// Compile into a directory owned by this test process under Cargo's
/// integration-test scratch directory, removed again by [`Scratch`]'s exit
/// hook so a passing run leaves nothing behind.
fn compile(run: impl FnOnce(&mut Command) -> std::process::Output) -> PathBuf {
    // One directory per process and per inclusion of this module (a binary
    // may include it from more than one support module).
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "arc-fixture-interfaces-{}-{}",
        std::process::id(),
        module_path!().replace("::", "-")
    ));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    Scratch::register(&directory);
    let source = directory.join("interfaces.c");
    let library = directory.join("interfaces-library");
    fs::write(&source, SOURCE).unwrap();
    let mut compiler = Command::new("/usr/bin/cc");
    compiler
        .env_clear()
        .env("HOME", &directory)
        .env("PATH", "/usr/bin:/bin");
    if cfg!(target_os = "macos") {
        compiler.arg("-dynamiclib");
    } else {
        compiler.args(["-shared", "-fPIC"]);
    }
    compiler.arg("-o").arg(&library).arg(&source);
    let output = run(&mut compiler);
    assert!(
        output.status.success(),
        "fixture interface compiler failed: {output:?}"
    );
    library
}

/// Removes the process-owned compile directory when the test process exits.
struct Scratch;

impl Scratch {
    fn register(directory: &Path) {
        static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
        if DIRECTORY.set(directory.to_owned()).is_ok() {
            extern "C" fn remove() {
                if let Some(directory) = DIRECTORY.get() {
                    let _ = fs::remove_dir_all(directory);
                }
            }
            // SAFETY: `remove` is a plain `extern "C"` function with no
            // arguments; atexit only stores the pointer and calls it once at
            // normal process exit.
            unsafe { libc::atexit(remove) };
        }
    }
}
