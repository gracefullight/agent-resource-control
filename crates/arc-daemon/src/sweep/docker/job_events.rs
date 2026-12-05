//! SWP-035 item 2 for `docker run`: an ARC `LOCAL_CONTAINER` Job of a
//! `docker run --rm IMAGE` leaves no container behind, and Job rows hold no
//! command by design. The engine's own event history links them: for each
//! Job window the pass reads the container `create` events inside it
//! (`docker events --since --until`, a bounded read that returns at once for
//! a past window) and counts the end of that Job as use of each image those
//! containers ran. Nothing here deletes; a failed read adds no evidence.
use super::{inventory::call, plan::JobWindow};
use std::{collections::BTreeMap, path::Path};

/// At most this many Job windows are read per pass (newest first).
const MAX_WINDOWS: usize = 32;

/// The engine's reference for an image as a container event names it:
/// a tagless name means `:latest`; an id or a digest stays as it is.
pub(crate) fn normalize(reference: &str) -> String {
    if reference.starts_with("sha256:") || reference.contains('@') {
        return reference.to_owned();
    }
    let name = reference.rsplit('/').next().unwrap_or(reference);
    if name.contains(':') {
        reference.to_owned()
    } else {
        format!("{reference}:latest")
    }
}

/// A Unix timestamp with ms precision, as `docker events` accepts it.
fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

/// Image reference → the end of the latest Job window in which the engine
/// created a container from it.
pub(crate) async fn run_uses(executable: &Path, jobs: &[JobWindow]) -> BTreeMap<String, u64> {
    let mut uses = BTreeMap::new();
    for job in jobs.iter().take(MAX_WINDOWS) {
        let since = seconds(job.start_ms);
        let until = seconds(job.end_ms);
        let Ok(output) = call(
            executable,
            &[
                "events",
                "--since",
                &since,
                "--until",
                &until,
                "--filter",
                "type=container",
                "--filter",
                "event=create",
                "--format",
                "{{.Actor.Attributes.image}}",
            ],
        )
        .await
        else {
            continue;
        };
        if !output.success {
            continue;
        }
        for line in output.stdout_text().lines().map(str::trim) {
            if line.is_empty() {
                continue;
            }
            let end = uses.entry(normalize(line)).or_insert(job.end_ms);
            *end = (*end).max(job.end_ms);
        }
    }
    uses
}

/// The latest run use of an image under any of its tags or its id.
pub(crate) fn image_use(uses: &BTreeMap<String, u64>, id: &str, tags: &[String]) -> Option<u64> {
    tags.iter()
        .map(|tag| normalize(tag))
        .chain(std::iter::once(id.to_owned()))
        .filter_map(|reference| uses.get(&reference).copied())
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_are_read_with_millisecond_bounds() {
        assert_eq!(seconds(1_700_000_000_042), "1700000000.042");
    }

    #[test]
    fn event_references_match_an_image_by_tag_latest_or_id() {
        assert_eq!(normalize("app"), "app:latest");
        assert_eq!(
            normalize("registry:5000/team/app"),
            "registry:5000/team/app:latest"
        );
        assert_eq!(normalize("app:dev"), "app:dev");
        assert_eq!(normalize("sha256:abc"), "sha256:abc");
        let uses = BTreeMap::from([("app:latest".to_owned(), 10), ("sha256:id2".to_owned(), 20)]);
        assert_eq!(
            image_use(&uses, "sha256:id1", &["app".to_owned()]),
            Some(10)
        );
        assert_eq!(image_use(&uses, "sha256:id2", &[]), Some(20));
        assert_eq!(
            image_use(&uses, "sha256:id3", &["other:1".to_owned()]),
            None
        );
    }
}
