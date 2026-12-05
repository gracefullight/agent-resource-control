//! The Lane B corpus cases (`detector_corpus/lane_b.json`) on both
//! production routes: built `arcctl classify --json --diagnostics` and built
//! `arcctl exec`, whose recorded job must carry the same four fields.
//! Classification starts no stub; exec starts the offline stub, never a tool.
use crate::harness::{load, Case, Harness};
use crate::journey::{self, output_with_input};
use std::{fs, os::unix::fs::symlink, path::Path};

pub const LANE_B: &str = include_str!("../detector_corpus/lane_b.json");

/// The Lane B cases whose ids start with one of `prefixes`, in file order.
pub fn select(prefixes: &[&str]) -> Vec<Case> {
    let cases: Vec<Case> = load(LANE_B)
        .into_iter()
        .filter(|case| prefixes.iter().any(|prefix| case.id.starts_with(prefix)))
        .collect();
    assert!(!cases.is_empty(), "no Lane B case matches {prefixes:?}");
    cases
}

pub fn jobs(h: &Harness) -> i64 {
    journey::database(&h.f)
        .query_row("SELECT count(*) FROM jobs", [], |r| r.get(0))
        .unwrap()
}

/// The four classification fields of the last recorded job.
pub fn last_job(h: &Harness) -> [String; 4] {
    journey::database(&h.f)
        .query_row(
            "SELECT j.job_class,j.locality,l.classification_reason,l.classification_uncertainty \
             FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id ORDER BY j.rowid DESC LIMIT 1",
            [],
            |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
        )
        .unwrap()
}

/// `arcctl exec -- <command>` in `cwd` with the echo stub: it runs once,
/// exits 17, and exactly one job is recorded, whose fields are returned.
pub fn exec(h: &Harness, cwd: &Path, command: &str) -> [String; 4] {
    let before = jobs(h);
    let mut cli = h.s.arcctl(&h.f, cwd);
    cli.args(["exec", "--"])
        .args(command.split(' '))
        .env("ARC_FIXTURE_MODE", "echo");
    let output = output_with_input(&mut cli, b"input\n", "arcctl exec");
    assert_eq!(output.status.code(), Some(17), "{command}: {output:?}");
    assert_eq!(jobs(h), before + 1, "{command}");
    last_job(h)
}

/// A program named by a relative path (an arbitrary test binary) is the
/// offline stub at that path inside the case directory.
fn place_relative_program(dir: &Path, command: &str) {
    let program = command.split(' ').next().unwrap_or_default();
    if program.contains('/') {
        let path = dir.join(program);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        if !path.exists() {
            symlink(journey::binary("arc-exec-fixture"), &path).unwrap();
        }
    }
}

/// Classify every case (no stub start), then run it through `arcctl exec`:
/// both routes give the labelled fields.
pub fn check_both_routes(h: &Harness, cases: &[Case]) {
    for case in cases {
        let classified = h.run(case);
        assert_eq!(
            classified, case.expected,
            "classify {} `{}`",
            case.id, case.command
        );
        assert_eq!(h.starts(), 0, "classify {} started a tool stub", case.id);
        let dir = h.directory(case);
        place_relative_program(&dir, &case.command);
        let executed = exec(h, &dir, &case.command);
        assert_eq!(
            executed, case.expected,
            "exec {} `{}`",
            case.id, case.command
        );
    }
    assert_eq!(h.starts(), 0, "classification started a tool stub");
}
