use super::{runtime, stage, Fixture, Sandbox};
use serde_json::Value;
use std::path::Path;

/// `arcctl meter snapshot --json`, parsed.
pub(super) fn snapshot(f: &Fixture, s: &Sandbox, cwd: &Path) -> Option<Value> {
    let output = runtime::child_watchdog::output(
        s.arcctl(f, cwd).args(["meter", "snapshot", "--json"]),
        "arcctl meter snapshot",
    )
    .unwrap();
    output
        .status
        .success()
        .then(|| serde_json::from_slice(&output.stdout).unwrap())
}

/// Count entries that are currently queued in the fixture's database.
pub(super) fn queued(db: &rusqlite::Connection) -> u64 {
    db.query_row(
        "SELECT count(*) FROM traffic_entries WHERE state='QUEUED'",
        [],
        |r| r.get::<_, i64>(0),
    )
    .unwrap() as u64
}

/// One `arcctl exec -- cargo build` that runs until its input is closed.
pub(super) fn hold(
    f: &Fixture,
    s: &Sandbox,
    project: &Path,
    marker: &Path,
    name: &str,
) -> stage::Run {
    let mut command = s.arcctl(f, project);
    command
        .args(["exec", "--", "cargo", "build"])
        .env("ARC_FIXTURE_MODE", "echo")
        .env("ARC_FIXTURE_MARKER", marker);
    stage::Run::start(&mut command, &f.root, name)
}
