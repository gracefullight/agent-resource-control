//! Every Lane A corpus case on each production route that classifies the
//! native families today: built `arcctl classify` against the daemon, built
//! `arcctl exec` (the record the daemon admitted and stored) and built
//! `arcctl job diagnostics --json` for that admitted job, which reads the
//! negotiated diagnostics of the daemon.
use crate::harness::{fields, load, Case, Harness};
use crate::journey::{self, output_with_input};
use std::{os::unix::fs::symlink, path::Path};

/// The Lane A labelled cases; the same file the DET-015 corpus counts.
pub fn cases(ids: &[&str]) -> Vec<Case> {
    let all = load(include_str!("../detector_corpus/lane_a.json"));
    let selected: Vec<Case> = all
        .into_iter()
        .filter(|case| ids.contains(&case.id.as_str()))
        .collect();
    assert_eq!(
        selected.len(),
        ids.len(),
        "every named case is in lane_a.json"
    );
    selected
}

/// The stored record of the most recently registered job.
fn last_job(h: &Harness) -> (String, [String; 4]) {
    journey::database(&h.f)
        .query_row(
            "SELECT j.id, j.job_class, j.locality, l.classification_reason, \
             l.classification_uncertainty FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id \
             ORDER BY j.rowid DESC LIMIT 1",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    [row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?],
                ))
            },
        )
        .expect("arcctl exec registered a job")
}

fn job_count(h: &Harness) -> i64 {
    journey::database(&h.f)
        .query_row("SELECT count(*) FROM jobs", [], |row| row.get(0))
        .unwrap()
}

fn active_permits(h: &Harness) -> i64 {
    journey::database(&h.f)
        .query_row(
            "SELECT count(*) FROM permits WHERE state='ACTIVE'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// `arcctl exec` of the case's argv in its directory; the stub exits 0.
fn exec(h: &Harness, dir: &Path, case: &Case, marker: &Path) -> (String, [String; 4]) {
    let argv: Vec<&str> = case.command.split(' ').collect();
    if let Some(local) = argv[0].strip_prefix("./") {
        // A wrapper script (`./gradlew`) is the project's own file.
        let path = dir.join(local);
        if !path.exists() {
            symlink(journey::binary("arc-exec-fixture"), path).unwrap();
        }
    }
    let before = job_count(h);
    let mut cli = h.s.arcctl(&h.f, dir);
    cli.args(["exec", "--"])
        .args(&argv)
        .env("ARC_FIXTURE_MODE", "success")
        .env("ARC_FIXTURE_MARKER", marker);
    let output = output_with_input(&mut cli, b"", "arcctl exec");
    assert!(output.status.success(), "{}: {output:?}", case.command);
    assert_eq!(
        job_count(h),
        before + 1,
        "{}: one admitted job",
        case.command
    );
    last_job(h)
}

/// `arcctl job diagnostics <id> --json`: the negotiated stored record.
fn diagnostics(h: &Harness, dir: &Path, job: &str) -> [String; 4] {
    let mut cli = h.s.arcctl(&h.f, dir);
    cli.args(["job", "diagnostics", job, "--json"]);
    let output = output_with_input(&mut cli, b"", "arcctl job diagnostics");
    assert!(output.status.success(), "{job}: {output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    fields(&value["classification"])
}

/// Each named case on all routes, in order: `arcctl classify` first (it
/// starts nothing), then `arcctl exec` of the same argv (its stub starts
/// exactly once) and the diagnostics of that admitted job.
pub fn on_all_routes(ids: &[&str]) {
    let _serial = crate::support::serial();
    let h = Harness::start();
    let marker = h.s.home.join("exec-starts");
    for (at, case) in cases(ids).iter().enumerate() {
        let actual = h.run(case);
        assert_eq!(actual, case.expected, "classify `{}`", case.command);
        assert_eq!(h.starts(), 0, "classification started a tool stub");

        let dir = h.directory(case);
        let (job, stored) = exec(&h, &dir, case, &marker);
        assert_eq!(stored, case.expected, "exec `{}`", case.command);
        assert_eq!(
            diagnostics(&h, &dir, &job),
            case.expected,
            "job diagnostics `{}`",
            case.command
        );
        assert_eq!(journey::starts(&marker), at + 1, "{}", case.command);
        assert_eq!(active_permits(&h), 0, "{}: permit released", case.command);
    }
    assert_eq!(h.starts(), 0, "classification started a tool stub");
    h.finish();
}
