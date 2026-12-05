//! SWP-025 capture: the container id of a Job's own local `docker run`.
//!
//! Only a command the DET-011 endpoint path classified `LOCAL_CONTAINER`
//! (a proven local engine; remote contexts are never touched) and whose
//! subcommand is `run` is changed: `arcctl exec` reserves the owner-only
//! directory `<ARC data dir>/docker-artifacts/<job id>/` and adds
//! `--cidfile <that dir>/cid` right after `run`. The Docker CLI writes the
//! container id there ("Write the container ID to the file",
//! <https://docs.docker.com/reference/cli/docker/container/run/>); the daemon
//! reads it only after the Job has ended and corroborates it with `docker
//! inspect` (`Created` inside the Job window). Nothing else is read or
//! stored here: the Job row still holds no command.
//!
//! `docker container create` is not classified by DET-011, so it is never
//! changed. A user's own `--cidfile` is not an option the classifier
//! understands, so such a run is never `LOCAL_CONTAINER` and is left as is.
//! Any failure to reserve the directory leaves the argv unchanged
//! (fail-open for the run, nothing recorded for the Sweeper).
use arc_detector::{Classification, Locality};
use arc_ipc::{jobs::JobId, sweep::docker as wire};
use std::{ffi::OsString, fs, os::unix::fs::DirBuilderExt, path::PathBuf};

/// Docker's global options that take a value, as DET-011 accepts them.
const VALUED_GLOBALS: [&str; 5] = ["--context", "-c", "--host", "-H", "--config"];

/// The index of the `run` subcommand of a `docker [globals] run ...` argv.
fn run_index(argv: &[OsString]) -> Option<usize> {
    let program = std::path::Path::new(argv.first()?).file_name()?;
    if program != "docker" {
        return None;
    }
    let mut at = 1;
    while let Some(arg) = argv.get(at).and_then(|arg| arg.to_str()) {
        if VALUED_GLOBALS.contains(&arg) {
            at += 2;
        } else if arg.starts_with('-') {
            at += 1;
        } else {
            return (arg == "run").then_some(at);
        }
    }
    None
}

/// The cidfile to add after `argv[index]`, with its directory reserved, or
/// `None` when this run is not captured.
pub(super) fn capture(
    argv: &[OsString],
    job_id: &JobId,
    classification: &Classification,
) -> Option<(usize, PathBuf)> {
    if classification.locality != Locality::LocalContainer {
        return None;
    }
    let index = run_index(argv)?;
    if argv.iter().any(|arg| {
        arg.to_str()
            .is_some_and(|a| a == "--cidfile" || a.starts_with("--cidfile="))
    }) {
        return None;
    }
    let database = arc_core::database_path().ok()?;
    let data_dir = database.parent()?;
    if !data_dir.is_dir() {
        return None;
    }
    let dir = wire::artifact_dir(data_dir, job_id.as_str())?;
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    match builder.create(dir.parent()?) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return None,
    }
    // A fresh Job id never names an existing directory; one that exists is
    // not this Job's and is not reused.
    builder.create(&dir).ok()?;
    Some((index, dir.join(wire::CIDFILE)))
}

/// The argv with `--cidfile <path>` inserted after `argv[index]`.
pub(super) fn with_cidfile(
    argv: &[OsString],
    index: usize,
    path: &std::path::Path,
) -> Vec<OsString> {
    let mut args = argv[..=index].to_vec();
    args.push("--cidfile".into());
    args.push(path.as_os_str().to_owned());
    args.extend_from_slice(&argv[index + 1..]);
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_a_docker_run_subcommand_is_located_after_valued_globals() {
        assert_eq!(run_index(&argv(&["docker", "run", "app"])), Some(1));
        assert_eq!(
            run_index(&argv(&["docker", "--context", "run", "run", "app"])),
            Some(3)
        );
        assert_eq!(
            run_index(&argv(&["docker", "-H=unix:///s", "run", "app"])),
            Some(2)
        );
        assert_eq!(run_index(&argv(&["docker", "build", "."])), None);
        assert_eq!(run_index(&argv(&["docker", "create", "app"])), None);
        assert_eq!(run_index(&argv(&["podman", "run", "app"])), None);
    }

    #[test]
    fn the_cidfile_follows_run_and_keeps_every_user_argument() {
        let path = std::path::Path::new("/d/cid");
        assert_eq!(
            with_cidfile(&argv(&["docker", "-c", "x", "run", "--rm", "app"]), 3, path),
            argv(&[
                "docker",
                "-c",
                "x",
                "run",
                "--cidfile",
                "/d/cid",
                "--rm",
                "app"
            ])
        );
    }
}
