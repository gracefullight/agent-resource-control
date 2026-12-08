//! Whether the other `traffic_native_tools` consumer runs in this `cargo` run.
//!
//! The run-scoped removal keeps a key until both consumers release it. A run
//! that cannot start the other binary, such as the runner's isolated rerun
//! `cargo test -p arc-daemon --test traffic_native_tools`, has no follower, so
//! its key must go at exit. Otherwise the four Swift trees (about 517 MB
//! allocated) stay under target/ past the 500 MB hygiene limit.

/// The package whose binary is this process's other consumer.
pub fn peer_package() -> &'static str {
    if cfg!(arc_desktop_suite_host) {
        "arc-daemon"
    } else {
        "arc-desktop"
    }
}

/// Whether the parent `cargo` invocation also runs `peer`; true when unknown,
/// which keeps the key for the follower as before.
pub fn peer_follows(peer: &str) -> bool {
    parent_arguments().is_none_or(|arguments| selects(&arguments, peer))
}

/// Cargo's package selection: `--workspace`/`--all` minus `--exclude`, else
/// any `-p`/`--package`, else every member of the virtual workspace. A parent
/// that is not `cargo` runs this binary alone.
pub fn selects(arguments: &[String], peer: &str) -> bool {
    let is_cargo = arguments.first().is_some_and(|program| {
        let name = program.rsplit('/').next().unwrap_or(program);
        name == "cargo" || name.starts_with("cargo-")
    });
    if !is_cargo {
        return false;
    }
    let (mut workspace, mut packages, mut excluded) = (false, Vec::new(), Vec::new());
    let mut words = arguments.iter().skip(1).map(String::as_str);
    while let Some(word) = words.next() {
        match word {
            "--" => break,
            "--workspace" | "--all" => workspace = true,
            "-p" | "--package" => packages.extend(words.next()),
            "--exclude" => excluded.extend(words.next()),
            _ => {
                if let Some(name) = word.strip_prefix("--package=") {
                    packages.push(name);
                } else if let Some(name) = word.strip_prefix("--exclude=") {
                    excluded.push(name);
                } else if let Some(name) =
                    word.strip_prefix("-p").filter(|_| !word.starts_with("--"))
                {
                    packages.push(name);
                }
            }
        }
    }
    let named = |names: &[&str]| {
        names
            .iter()
            .any(|spec| spec.split('@').next() == Some(peer))
    };
    if workspace {
        !named(&excluded)
    } else {
        packages.is_empty() || named(&packages)
    }
}

#[cfg(target_os = "macos")]
fn parent_arguments() -> Option<Vec<String>> {
    let mut bytes = vec![0u8; 1 << 20];
    let mut mib = [libc::CTL_KERN, 49, unsafe { libc::getppid() }]; // KERN_PROCARGS2
    let mut len = bytes.len();
    if unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            mib.len() as u32,
            bytes.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    } != 0
    {
        return None;
    }
    let argc = u32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    // The executable path, its NUL padding, then argc NUL-terminated words.
    let mut fields = bytes.get(4..len)?.split(|byte| *byte == 0);
    fields.next()?;
    let words: Vec<_> = fields
        .skip_while(|field| field.is_empty())
        .take(argc)
        .map(|field| String::from_utf8_lossy(field).into_owned())
        .collect();
    (words.len() == argc).then_some(words)
}

#[cfg(not(target_os = "macos"))]
fn parent_arguments() -> Option<Vec<String>> {
    let parent = unsafe { libc::getppid() };
    let bytes = std::fs::read(format!("/proc/{parent}/cmdline")).ok()?;
    let words = bytes.strip_suffix(&[0]).unwrap_or(&bytes);
    Some(
        words
            .split(|byte| *byte == 0)
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::{parent_arguments, selects};

    fn runs_desktop(command: &str) -> bool {
        let arguments: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
        selects(&arguments, "arc-desktop")
    }

    #[cfg_attr(not(arc_desktop_suite_host), test)]
    fn only_a_cargo_run_that_selects_the_peer_package_keeps_the_key() {
        assert!(runs_desktop(
            "/rust/bin/cargo test --workspace --no-fail-fast"
        ));
        assert!(runs_desktop("cargo test --all-targets"));
        assert!(runs_desktop("cargo test -p arc-daemon -p arc-desktop"));
        assert!(runs_desktop(
            "cargo test --package=arc-desktop@0.1.0 --test traffic_native_tools"
        ));
        assert!(runs_desktop("cargo test -parc-desktop"));
        assert!(!runs_desktop(
            "cargo test -p arc-daemon --test traffic_native_tools"
        ));
        assert!(!runs_desktop(
            "cargo test --workspace --exclude arc-desktop"
        ));
        assert!(!runs_desktop(
            "cargo test --workspace --exclude=arc-desktop"
        ));
        assert!(!runs_desktop(
            "cargo test -p arc-daemon -- --package arc-desktop"
        ));
        assert!(!runs_desktop(
            "/target/debug/deps/traffic_native_tools-0123"
        ));
        assert!(!runs_desktop(""));
    }

    #[cfg_attr(not(arc_desktop_suite_host), test)]
    fn the_parent_cargo_invocation_is_read_word_for_word() {
        let arguments = parent_arguments().expect("the parent's arguments are readable");
        let program = arguments.first().expect("the parent has argv[0]");
        // Under `cargo test` the reader sees cargo's own subcommand word.
        if program.rsplit('/').next() == Some("cargo") {
            assert!(arguments.iter().any(|word| word == "test"), "{arguments:?}");
        }
    }
}
