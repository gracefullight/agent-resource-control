//! One admission test per class Lane A introduces, through built `arcctl
//! exec` against a real daemon. A separate job of the same class (an
//! existing Cargo form, admitted on its own route) holds that class's only
//! permit. The catalogue tool, an offline stub named for it on the
//! temporary PATH, must then wait with zero starts; after the holder
//! releases it runs exactly once with the caller's arguments, cwd,
//! environment, streams and exit status unchanged, and its permit is
//! released.
use crate::harness::Harness;
use crate::journey::{self, eventually, output_with_input};
use crate::runtime::{child_watchdog, instrumentation, OwnedChild};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
};

pub struct Admission {
    /// The catalogue tool and its arguments (one argument holds a space).
    pub argv: &'static [&'static str],
    pub class: &'static str,
    pub reason: &'static str,
    /// The existing Cargo subcommand of the same class that holds the permit.
    pub holder: &'static str,
}

const STDIN: &[u8] = b"stdin\0bytes\nsecond line\n";
const SENTINEL: &str = "environment-sentinel two words";

/// An offline stub for `tool`: it records the exact environment it was
/// started with, then becomes the recording fixture child with the same
/// arguments (which echoes stdin, prints its argv and cwd, writes stderr
/// and exits 17).
fn report_stub(h: &Harness, tool: &str) {
    let path = h.s.bin.join(tool);
    fs::write(
        &path,
        "#!/bin/sh\n/usr/bin/env > \"$LANE_A_ENV_REPORT\" || exit 3\n\
         exec \"$LANE_A_FIXTURE\" \"$@\"\n",
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn configure(command: &mut Command, admission: &Admission, h: &Harness, marker: &Path) {
    command
        .args(&admission.argv[1..])
        .env("ARC_FIXTURE_MODE", "echo")
        .env("ARC_FIXTURE_MARKER", marker)
        .env("LANE_A_ENV_REPORT", h.s.home.join("environment"))
        .env("LANE_A_FIXTURE", journey::binary("arc-exec-fixture"))
        .env("CUSTOM_VALUE", SENTINEL);
}

/// The reported environment, read once and removed for the next run.
fn reported(h: &Harness) -> BTreeMap<String, String> {
    let path = h.s.home.join("environment");
    let text = fs::read_to_string(&path).expect("the stub reported its environment");
    fs::remove_file(path).unwrap();
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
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

/// The stored record of the job whose wrapper process is `observer`.
fn record(h: &Harness, observer: u32) -> Option<[String; 4]> {
    journey::database(&h.f)
        .query_row(
            "SELECT j.job_class, j.locality, l.classification_reason, \
             l.classification_uncertainty FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id \
             WHERE l.observer_pid=?1",
            [observer],
            |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?]),
        )
        .ok()
}

pub fn waits_for_a_held_permit_then_runs_once(admission: Admission) {
    let _serial = crate::support::serial();
    let h = Harness::start();
    let tool = admission.argv[0];
    report_stub(&h, tool);
    h.stub("cargo");
    let dir = h.s.project(&format!("admission-{tool}"));
    let marker = h.s.home.join("subject-starts");

    // The tool run directly: the expected arguments, cwd, environment,
    // streams and exit status.
    let mut direct = h.s.command(&h.f, h.s.bin.join(tool), &dir);
    configure(&mut direct, &admission, &h, &marker);
    let expected = output_with_input(&mut direct, STDIN, "direct catalogue tool");
    assert_eq!(expected.status.code(), Some(17), "{expected:?}");
    let expected_environment = reported(&h);
    let mut required = BTreeMap::from([("CUSTOM_VALUE".to_owned(), SENTINEL.to_owned())]);
    instrumentation::include_expected(&mut required);
    for (key, value) in &required {
        assert_eq!(expected_environment.get(key), Some(value), "{key}");
    }
    assert_eq!(journey::starts(&marker), 1);
    fs::remove_file(&marker).unwrap();

    // A separate job of the same class holds the class's only permit.
    let holder_marker = h.s.home.join("holder-starts");
    let mut holder = h.s.arcctl(&h.f, &dir);
    holder
        .args(["exec", "--", "cargo", admission.holder])
        .env("ARC_FIXTURE_MODE", "tty")
        .env("ARC_FIXTURE_MARKER", &holder_marker)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut holder = OwnedChild::new(holder.spawn().unwrap());
    eventually("holder started under its permit", || {
        journey::starts(&holder_marker) == 1
    });
    let holder_record = record(&h, holder.id()).expect("holder job recorded");
    assert_eq!(holder_record[0], admission.class, "{holder_record:?}");
    assert_eq!(active_permits(&h), 1);

    let mut subject = h.s.arcctl(&h.f, &dir);
    subject.args(["exec", "--", tool]);
    configure(&mut subject, &admission, &h, &marker);
    subject
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut subject = OwnedChild::new(subject.spawn().unwrap());
    let observer = subject.id();
    eventually("catalogue job queued behind the held permit", || {
        journey::queue_state(&journey::database(&h.f), observer).as_deref() == Some("QUEUED")
    });
    assert_eq!(
        journey::starts(&marker),
        0,
        "started while the permit is held"
    );
    assert_eq!(
        record(&h, observer).unwrap(),
        [admission.class, "HOST_LOCAL", admission.reason, "NONE"].map(str::to_owned)
    );
    assert_eq!(active_permits(&h), 1);
    assert!(subject.try_wait().unwrap().is_none());

    // Release the holder; the queued tool is granted and starts once.
    holder
        .stdin
        .take()
        .unwrap()
        .write_all(b"release\n")
        .unwrap();
    let status = child_watchdog::wait_child(&mut holder.child, "permit holder").unwrap();
    assert_eq!(status.code(), Some(17));
    eventually("catalogue job started after release", || {
        journey::starts(&marker) == 1
    });
    let mut input = subject.stdin.take().unwrap();
    input.write_all(STDIN).unwrap();
    drop(input);
    let actual = subject.wait_with_output().unwrap();
    assert_eq!(actual.status.code(), expected.status.code());
    assert_eq!(actual.stdout, expected.stdout, "arguments, cwd and stdin");
    assert!(
        actual.stderr.ends_with(&expected.stderr),
        "{}",
        String::from_utf8_lossy(&actual.stderr)
    );
    let mut actual_environment = reported(&h);
    instrumentation::normalize_actual(&mut actual_environment, &expected_environment);
    assert_eq!(actual_environment, expected_environment, "environment");
    assert_eq!(journey::starts(&marker), 1, "exactly one start");
    assert_eq!(
        journey::queue_state(&journey::database(&h.f), observer).as_deref(),
        Some("COMPLETED")
    );
    assert_eq!(active_permits(&h), 0, "every permit released");
    assert_eq!(h.starts(), 0);
    h.finish();
}
