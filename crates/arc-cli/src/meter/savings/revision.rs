//! Content revision evidence for one explicit workload invocation.
//!
//! The digest covers the resolved executable, the interpreter named by a
//! `#!` line (and an `env`-resolved program), and every argument that names a
//! regular file relative to the working directory. Other inputs, such as a
//! source tree a build tool reads, are the caller's declared scope. Any file
//! that cannot be read completely within the bounds yields no revision, which
//! makes the observation non-comparable rather than silently matching.
//! A shell reads its program from its first operand only. An inline (`-c`)
//! program, one read from standard input (`-s`, `-`, or no operand) and other
//! option forms can reference files that are not argv operands, so such
//! invocations, including through a `#!` line, have no verifiable revision.
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs::File,
    io::Read,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_FILES: usize = 64;
const SHEBANG_BYTES: usize = 256;

struct Hasher {
    hash: Sha256,
    budget: u64,
    files: usize,
}

impl Hasher {
    fn frame(&mut self, tag: &[u8], bytes: &[u8]) {
        self.hash.update((tag.len() as u64).to_be_bytes());
        self.hash.update(tag);
        self.hash.update((bytes.len() as u64).to_be_bytes());
        self.hash.update(bytes);
    }

    /// Hash one regular file's complete content, read through one descriptor.
    fn file(&mut self, role: &[u8], path: &Path) -> Option<()> {
        self.files += 1;
        if self.files > MAX_FILES {
            return None;
        }
        let mut file = File::open(path).ok()?;
        let metadata = file.metadata().ok()?;
        let size = metadata.len();
        if !metadata.is_file() || size > MAX_FILE_BYTES || size > self.budget {
            return None;
        }
        self.budget -= size;
        self.frame(b"file", role);
        self.hash.update(size.to_be_bytes());
        let mut buffer = vec![0u8; 64 * 1024];
        let mut read = 0u64;
        loop {
            let count = file.read(&mut buffer).ok()?;
            if count == 0 {
                break;
            }
            read += count as u64;
            if read > size {
                return None;
            }
            self.hash.update(&buffer[..count]);
        }
        (read == size).then_some(())
    }
}

fn executable_in_path(program: &[u8]) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|p| p.join(std::ffi::OsStr::from_bytes(program)))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

const SHELLS: [&str; 12] = [
    "sh", "bash", "dash", "zsh", "ksh", "mksh", "ash", "yash", "posh", "csh", "tcsh", "fish",
];

fn is_shell(name: Option<&std::ffi::OsStr>) -> bool {
    name.and_then(|n| n.to_str())
        .is_some_and(|n| SHELLS.contains(&n))
}

/// Option words that keep a shell reading its program from the script
/// operand. Anything else, including long options and options that take an
/// argument, an inline command, standard input or interactive input, is
/// unverifiable.
fn plain_shell_option(word: &[u8]) -> bool {
    matches!(word.first(), Some(b'-' | b'+'))
        && word.len() > 1
        && word[1..].iter().all(|b| {
            b.is_ascii_alphabetic() && !matches!(b, b'c' | b's' | b'i' | b'o' | b'O' | b'C' | b't')
        })
}

/// The interpreter and, for `env`, the program it would resolve.
fn interpreters(executable: &Path) -> Option<Vec<PathBuf>> {
    let mut head = [0u8; SHEBANG_BYTES];
    let mut file = File::open(executable).ok()?;
    let mut length = 0;
    while length < head.len() {
        match file.read(&mut head[length..]).ok()? {
            0 => break,
            count => length += count,
        }
    }
    let head = &head[..length];
    let Some(line) = head.strip_prefix(b"#!") else {
        return Some(Vec::new());
    };
    // A line beyond the bound is unverifiable rather than truncated.
    let end = line.iter().position(|b| *b == b'\n')?;
    let mut words = line[..end]
        .split(|b| *b == b' ' || *b == b'\t')
        .filter(|w| !w.is_empty());
    let interpreter = PathBuf::from(std::ffi::OsStr::from_bytes(words.next()?));
    let mut found = vec![interpreter.clone()];
    let mut shell = interpreter.file_name().map(ToOwned::to_owned);
    if interpreter.file_name().is_some_and(|n| n == "env") {
        let program = words.find(|w| !w.starts_with(b"-"))?;
        found.push(executable_in_path(program)?);
        shell = Path::new(std::ffi::OsStr::from_bytes(program))
            .file_name()
            .map(ToOwned::to_owned);
    }
    // The kernel appends the script path after these words; a shell given an
    // operand or a stdin, inline or argument option there runs something else.
    if is_shell(shell.as_deref()) && !words.all(plain_shell_option) {
        return None;
    }
    Some(found)
}

/// `None` when any covered file cannot be read completely within the bounds.
pub(super) fn digest(executable: &Path, cwd: &Path, argv: &[OsString]) -> Option<String> {
    if opaque_shell_command(executable, cwd, argv) {
        return None;
    }
    let mut hasher = Hasher {
        hash: Sha256::new(),
        budget: MAX_TOTAL_BYTES,
        files: 0,
    };
    hasher.frame(b"domain", b"arc-savings-revision-v1");
    hasher.file(b"executable", executable)?;
    for interpreter in interpreters(executable)? {
        hasher.file(b"interpreter", &interpreter)?;
    }
    for (index, argument) in argv.iter().enumerate().skip(1) {
        let path = cwd.join(argument);
        if path.metadata().is_ok_and(|m| m.is_file()) {
            hasher.frame(b"operand", &(index as u64).to_be_bytes());
            hasher.file(b"operand", &path)?;
        }
    }
    Some(
        hasher
            .hash
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

/// True unless a shell's program is a regular file operand that this digest
/// covers. `argv[0]` is checked too, since a link name can select a shell.
fn opaque_shell_command(executable: &Path, cwd: &Path, argv: &[OsString]) -> bool {
    let names = [
        executable.file_name(),
        argv.first().and_then(|a| Path::new(a).file_name()),
    ];
    // `env` can select a shell or another interpreter after processing its
    // options; those nested invocations are not described by file operands.
    if names.iter().any(|n| n.is_some_and(|n| n == "env")) {
        return true;
    }
    if !names.iter().any(|n| is_shell(*n)) {
        return false;
    }
    let script = |arg: &OsString| !cwd.join(arg).metadata().is_ok_and(|m| m.is_file());
    let mut arguments = argv.iter().skip(1);
    while let Some(argument) = arguments.next() {
        let bytes = argument.as_bytes();
        if bytes == b"--" {
            return arguments.next().is_none_or(script);
        }
        if matches!(bytes.first(), Some(b'-' | b'+')) {
            if !plain_shell_option(bytes) {
                return true;
            }
            continue;
        }
        return script(argument);
    }
    // No operand: the program is read from standard input.
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn revision_tracks_content_interpreter_and_operands_and_fails_closed() {
        let dir = std::env::temp_dir().join(format!(
            "arc-rev-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(dir.clone());
        let script = dir.join("work");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let operand = dir.join("input");
        std::fs::write(&operand, "one").unwrap();
        let argv: Vec<OsString> = vec![script.clone().into(), "input".into(), "absent".into()];
        let first = digest(&script, &dir, &argv).unwrap();
        assert_eq!(digest(&script, &dir, &argv).as_ref(), Some(&first));
        std::fs::write(&operand, "two").unwrap();
        let changed_operand = digest(&script, &dir, &argv).unwrap();
        assert_ne!(changed_operand, first);
        std::fs::write(&script, "#!/bin/sh\nexit 0 # edited\n").unwrap();
        assert_ne!(digest(&script, &dir, &argv).unwrap(), changed_operand);
        std::fs::write(&script, format!("#!/bin/sh{}\n", " ".repeat(300))).unwrap();
        assert_eq!(digest(&script, &dir, &argv), None);
        std::fs::write(&script, "#!/definitely/missing/interpreter\n").unwrap();
        assert_eq!(digest(&script, &dir, &argv), None);
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o100)).unwrap();
        // An execute-only file cannot be read for evidence (unless run as root).
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(digest(&script, &dir, &argv), None);
        }
    }

    #[test]
    fn inline_stdin_and_env_shell_invocations_have_no_verifiable_revision() {
        let dir = std::env::temp_dir().join(format!(
            "arc-shell-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(dir.clone());
        std::fs::write(dir.join("work.sh"), "exit 0\n").unwrap();
        let argv = |args: &[&str]| args.iter().map(OsString::from).collect::<Vec<_>>();
        let sh = Path::new("/bin/sh");
        for args in [
            &["sh", "-c", "./work.sh --same"][..],
            &["sh", "-ec", "./work.sh"],
            &["sh", "--command", "./work.sh"],
            &["sh"],
            &["sh", "-s"],
            &["sh", "-s", "work.sh"],
            &["sh", "-es"],
            &["sh", "-"],
            &["sh", "-x"],
            &["sh", "--"],
            &["sh", "-i", "work.sh"],
            &["sh", "-o", "errexit", "work.sh"],
            &["sh", "--norc", "work.sh"],
            &["sh", "missing.sh"],
        ] {
            assert!(opaque_shell_command(sh, &dir, &argv(args)), "{args:?}");
        }
        // A link named like a shell selects that shell even under another path.
        assert!(opaque_shell_command(
            Path::new("/opt/busybox"),
            &dir,
            &argv(&["sh", "-s"])
        ));
        assert!(opaque_shell_command(
            Path::new("/usr/bin/env"),
            &dir,
            &argv(&["env", "sh", "-c", "./work.sh"])
        ));
        for args in [
            &["sh", "work.sh"][..],
            &["sh", "-ex", "work.sh"],
            &["sh", "+x", "--", "work.sh", "-s"],
        ] {
            assert!(!opaque_shell_command(sh, &dir, &argv(args)), "{args:?}");
        }
        assert!(digest(sh, &dir, &argv(&["sh", "-s"])).is_none());
        assert!(digest(sh, &dir, &argv(&["sh", "work.sh"])).is_some());
        // A `#!` line may also select stdin, an inline program or an operand.
        let script = dir.join("hashbang");
        for line in [
            "#!/bin/sh -s\n",
            "#!/bin/sh -c true\n",
            "#!/bin/sh other.sh\n",
            "#!/usr/bin/env sh -s\n",
        ] {
            std::fs::write(&script, line).unwrap();
            assert_eq!(
                digest(&script, &dir, &argv(&["hashbang"])),
                None,
                "{line:?}"
            );
        }
        std::fs::write(&script, "#!/bin/sh -e\n").unwrap();
        assert!(digest(&script, &dir, &argv(&["hashbang"])).is_some());
    }
}
