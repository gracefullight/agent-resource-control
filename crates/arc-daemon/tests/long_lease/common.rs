//! Shared steps of the TRF-019 target: one isolated daemon with optional
//! startup configuration, offline stubs, held `arcctl exec` children and
//! daemon-state reads.
use crate::{
    fixture,
    journey::{self, eventually, Sandbox},
    runtime::{child_watchdog, Fixture, OwnedChild},
};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub struct Env {
    pub f: Fixture,
    pub s: Sandbox,
    pub project: PathBuf,
    daemon: Option<OwnedChild>,
}

impl Env {
    /// A daemon with `config` added to its isolated environment, and every
    /// program in `stubs` an offline recording stub on the sandbox PATH.
    pub fn start(config: &[(&str, &str)], stubs: &[&str]) -> Self {
        let f = Fixture::new();
        let s = Sandbox::new(&f);
        for stub in stubs {
            s.stub(stub);
        }
        let project = s.project("project");
        let daemon = Some(fixture::daemon(&f, config));
        Self {
            f,
            s,
            project,
            daemon,
        }
    }

    pub fn marker(&self, name: &str) -> PathBuf {
        self.f.root.join(format!("{name}.starts"))
    }

    /// `arcctl exec -- <argv>` in the project; the stub records its starts
    /// in `marker` and, in `tty` mode, waits for one line on its stdin.
    pub fn exec(&self, argv: &[&str], mode: &str, marker: &Path) -> Command {
        let mut command = self.s.arcctl(&self.f, &self.project);
        command
            .arg("exec")
            .arg("--")
            .args(argv)
            .env("ARC_FIXTURE_MODE", mode)
            .env("ARC_FIXTURE_MARKER", marker)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        command.stdin(if mode == "tty" {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        command
    }

    pub fn db(&self) -> rusqlite::Connection {
        fixture::database(&self.f)
    }

    /// Stop the daemon and check its runtime report and database.
    pub fn finish(mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            daemon.stop(libc::SIGTERM);
        }
        self.f.report();
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            daemon.stop(libc::SIGTERM);
        }
    }
}

/// A started `tty` child that runs until [`Held::release`].
pub struct Held {
    pub child: OwnedChild,
    pub marker: PathBuf,
}

impl Held {
    pub fn spawn(mut command: Command, marker: PathBuf, label: &str) -> Self {
        let child = OwnedChild::new(command.stderr(Stdio::null()).spawn().unwrap());
        let mut held = Self { child, marker };
        eventually(label, || {
            if let Some(status) = held.child.try_wait().unwrap() {
                panic!("{label}: ended before it started: {status:?}");
            }
            journey::starts(&held.marker) == 1
        });
        held
    }

    /// One line on its stdin ends it; the fixture child exits 17.
    pub fn release(mut self, label: &str) {
        let mut input = self.child.stdin.take().unwrap();
        input.write_all(b"release\n").unwrap();
        drop(input);
        let status = child_watchdog::wait_child(&mut self.child.child, label).unwrap();
        assert_eq!(status.code(), Some(17), "{label}");
        assert_eq!(journey::starts(&self.marker), 1, "{label}: one start");
    }
}

/// Every permit of `class`, oldest first: job, state, reserved_at,
/// released_at and generation.
pub type Permit = (String, String, i64, Option<i64>, i64);
pub fn permits(db: &rusqlite::Connection, class: &str) -> Vec<Permit> {
    db.prepare(
        "SELECT p.job_id,p.state,p.reserved_at,p.released_at,p.generation FROM permits p
         JOIN jobs j ON j.id=p.job_id WHERE j.job_class=?1 ORDER BY p.rowid",
    )
    .unwrap()
    .query_map([class], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

/// The stored record and queue state of every job of `class`, oldest first.
pub fn jobs(db: &rusqlite::Connection, class: &str) -> Vec<(String, [String; 4], String)> {
    db.prepare(
        "SELECT j.id,j.job_class,j.locality,l.classification_reason,l.classification_uncertainty,
         t.state FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id
         JOIN traffic_entries t ON t.job_id=j.id WHERE j.job_class=?1 ORDER BY t.sequence",
    )
    .unwrap()
    .query_map([class], |r| {
        Ok((
            r.get(0)?,
            [r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?],
            r.get(5)?,
        ))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

pub fn record(class: &str, reason: &str) -> [String; 4] {
    [class, "HOST_LOCAL", reason, "NONE"].map(str::to_owned)
}

/// Each permit of `class` is RELEASED exactly once: one row per job, a
/// release time, and no ACTIVE row left.
#[track_caller]
pub fn assert_released_once(db: &rusqlite::Connection, class: &str, jobs: usize) {
    let rows = permits(db, class);
    assert_eq!(rows.len(), jobs, "{class}: {rows:?}");
    let mut ids: Vec<_> = rows.iter().map(|row| row.0.clone()).collect();
    ids.dedup();
    assert_eq!(ids.len(), jobs, "{class}: one permit per job: {rows:?}");
    for (_, state, reserved, released, _) in &rows {
        assert_eq!(state, "RELEASED", "{class}: {rows:?}");
        assert!(
            released.is_some_and(|at| at >= *reserved),
            "{class}: {rows:?}"
        );
    }
}
