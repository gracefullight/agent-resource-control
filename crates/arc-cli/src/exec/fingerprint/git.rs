//! The source-tree identity through the configured git executable only.
//!
//! Two read-only invocations, each with `--no-optional-locks` (so git never
//! takes `index.lock` against the user's own git), no stdin, no stderr and a
//! bounded timeout: `rev-parse --show-toplevel HEAD`, then `status
//! --porcelain=v2 -z --untracked-files=all`. The identity is HEAD plus one
//! SHA-256 over the status bytes and, for every listed path, its size and
//! modification time (or that it is missing). A timeout, a failure, oversized
//! output or anything unparseable is an unknown tree (`None`).
use arc_ipc::traffic::scheduling::SourceTreeIdentity;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_OUTPUT: u64 = 4 * 1024 * 1024;
const DOMAIN: &[u8] = b"arc.traffic.tree.v1\0";

pub(super) fn identity(git: &Path, cwd: &Path) -> Option<SourceTreeIdentity> {
    let revision = run(git, cwd, &["rev-parse", "--show-toplevel", "HEAD"])?;
    let revision = std::str::from_utf8(&revision).ok()?;
    let mut lines = revision.lines();
    let (top, head) = (Path::new(lines.next()?), lines.next()?.to_owned());
    if lines.next().is_some() || !top.is_absolute() {
        return None;
    }
    let status = run(
        git,
        cwd,
        &["status", "--porcelain=v2", "-z", "--untracked-files=all"],
    )?;
    let mut digest = Sha256::new();
    digest.update(DOMAIN);
    digest.update((status.len() as u64).to_be_bytes());
    digest.update(&status);
    for path in dirty_paths(&status)? {
        digest.update((path.len() as u64).to_be_bytes());
        digest.update(path);
        match top
            .join(std::ffi::OsStr::from_bytes(path))
            .symlink_metadata()
        {
            Ok(meta) => {
                digest.update([1]);
                for value in [meta.size(), meta.mtime() as u64, meta.mtime_nsec() as u64] {
                    digest.update(value.to_be_bytes());
                }
            }
            Err(_) => digest.update([0]),
        }
    }
    let status_digest = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let identity = SourceTreeIdentity {
        head,
        status_digest,
    };
    identity.is_valid().then_some(identity)
}

/// The path of every porcelain v2 record (`1`, `2`, `u`, `?`); `None` for
/// a record this parser does not know.
fn dirty_paths(status: &[u8]) -> Option<Vec<&[u8]>> {
    let mut paths = Vec::new();
    let mut records = status.split(|byte| *byte == 0).filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        let fields = |n: usize| record.splitn(n, |byte| *byte == b' ').nth(n - 1);
        let path = match record.first()? {
            b'1' => fields(9)?,
            b'2' => {
                // The original path follows as its own record.
                records.next()?;
                fields(10)?
            }
            b'u' => fields(11)?,
            b'?' | b'!' => record.get(2..)?,
            b'#' => continue,
            _ => return None,
        };
        paths.push(path);
    }
    Some(paths)
}

/// One bounded invocation: its stdout when it exits 0 within [`TIMEOUT`].
fn run(git: &Path, cwd: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut child = Command::new(git)
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = (&mut stdout)
            .take(MAX_OUTPUT + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = send.send(read);
    });
    let output = match receive.recv_timeout(TIMEOUT) {
        Ok(Ok(bytes)) if bytes.len() as u64 <= MAX_OUTPUT => Some(bytes),
        _ => None,
    };
    if output.is_none() {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    output.filter(|_| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_v2_records_yield_their_paths() {
        let status = b"1 .M N... 100644 100644 100644 aa bb src/a b.rs\0\
            2 R. N... 100644 100644 100644 aa bb R100 new.rs\0old.rs\0\
            u UU N... 100644 100644 100644 100644 aa bb cc both.rs\0? new dir/x\0";
        let paths = dirty_paths(status).unwrap();
        assert_eq!(
            paths,
            [&b"src/a b.rs"[..], b"new.rs", b"both.rs", b"new dir/x"]
        );
        assert_eq!(dirty_paths(b""), Some(Vec::new()));
        assert_eq!(dirty_paths(b"Z bogus\0"), None);
        assert_eq!(
            dirty_paths(b"2 R. N... 100644 100644 100644 aa bb R100 n\0"),
            None
        );
    }
}
