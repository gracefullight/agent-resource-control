//! Native fixture observation before and after a committed permit release.
use crate::{
    fixture,
    journey::{self, Sandbox},
    runtime::{child_watchdog, Fixture},
    summary::{identity, proven},
    tree,
};
use arc_core::process_identity::{probe_live, IdentityStatus};
use rusqlite::{params, Connection, TransactionBehavior};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};

pub fn start(
    f: &Fixture,
    s: &Sandbox,
    project: &Path,
    db: &Connection,
    lifeline: &fixture::Lifeline,
) -> (PathBuf, child_watchdog::Owned, String) {
    let directory = tree::directory(f, "managed-2");
    let mut exec = s.arcctl(f, project);
    lifeline
        .arm(&mut exec)
        .args(["exec", "--", fixture::PROGRAM, "build"])
        .env("ARC_ATTRIBUTION_DIR", &directory)
        .env("ARC_ATTRIBUTION_DETACH_CHILD", "1")
        .env("ARC_ATTRIBUTION_SELF_OBSERVE", f.root.join("self2.sock"))
        .stdin(Stdio::null());
    // Cause of a nondeterministic untracked second start under load
    // (TRACKING_UNCERTAIN): the test's own four burners (agent, outside,
    // Codex, respawn-2) still ran while this `arcctl exec` prepared, so the
    // CLI's fail-open preparation budget could expire. They pause until the
    // daemon's database shows this job RUNNING: an observed state.
    lifeline.pause();
    let second = child_watchdog::Owned::spawn(&mut exec).unwrap();
    let root = tree::published(&directory, "root.pid");
    let job = tree::running_job(db, root);
    lifeline.resume();
    (directory, second, job)
}

pub struct Context<'a> {
    pub f: &'a Fixture,
    pub s: &'a Sandbox,
    pub db: &'a Connection,
    pub project: &'a Path,
    pub programs: &'a fixture::Programs,
    pub lifeline: &'a fixture::Lifeline,
    pub directory: &'a Path,
    pub job: &'a str,
    pub second: &'a mut child_watchdog::Owned,
}

pub fn check(c: Context<'_>) -> f64 {
    let child = identity(tree::published(c.directory, "child.pid"));
    let _reaped = tree::Reaped(child.clone());
    let request = fixture::observation(c.directory, "child");
    journey::eventually("managed child observed as Proven", || {
        fixture::probe(&request).is_some_and(|p| proven(&p) > 0.0)
    });
    // Keep the cadence active while the surviving descendant is scanned.
    let keep_dir = tree::directory(c.f, "active-after-release");
    let mut keep = c.s.arcctl(c.f, c.project);
    c.lifeline
        .arm(&mut keep)
        .arg("exec")
        .arg("--")
        .arg(&c.programs.burner)
        .args(["burn", "keep-active"])
        .arg(&keep_dir)
        .env("ARC_ATTRIBUTION_SELF_OBSERVE", c.f.root.join("self2.sock"))
        .stdin(Stdio::null());
    // The same cause as in `start`: this tracked start prepares while the
    // fixture burners pause.
    c.lifeline.pause();
    let mut keep = child_watchdog::Owned::spawn(&mut keep).unwrap();
    let keep_pid = tree::published(&keep_dir, "keep-active.pid");
    let _keep_job = tree::running_job(c.db, keep_pid);
    c.lifeline.resume();
    tree::release(c.directory);
    assert!(c.second.wait("second managed job").unwrap().success());
    let (released, released_at): (String, i64) =
        c.db.query_row(
            "SELECT state,released_at FROM permits WHERE job_id=?1",
            [c.job],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(released, "RELEASED");
    let released_at = u64::try_from(released_at).unwrap();
    journey::eventually(
        "surviving child observed after its lease was released",
        || {
            fixture::probe(&request).is_some_and(|p| {
                p.lines.iter().any(|line| {
                    matches!(line,
                fixture::Line::Counted { confidence, delta_ns, scan, .. }
                if scan.start_ms > released_at && confidence == "unattributed" && *delta_ns > 0)
                })
            })
        },
    );
    let observation = fixture::probe(&request).unwrap();
    for line in &observation.lines {
        if let fixture::Line::Counted {
            confidence, scan, ..
        } = line
        {
            if scan.start_ms > released_at {
                assert_eq!(confidence, "unattributed", "post-release scan {line:?}");
            }
        }
    }
    let child_proven = proven(&observation);
    std::fs::write(c.directory.join("child-release"), "").unwrap();
    tree::release(&keep_dir);
    assert!(keep.wait("cadence holder").unwrap().success());
    journey::eventually("released child exited", || {
        probe_live(&child) != IdentityStatus::VerifiedMatch
    });
    child_proven
}

/// Simulate a recycled PID as `tree::recycle` does: the recorded child
/// identity of the RUNNING job now names another process. Returns the true
/// token.
///
/// Cause of a nondeterministic `database is locked` under load: a deferred
/// transaction read first and then upgraded to a write while the daemon's
/// writer held the lock, and SQLite answers that upgrade with SQLITE_BUSY at
/// once, without calling the busy handler, so the connection's 60 s busy
/// timeout never applied. Taking the write lock first waits through it.
pub fn recycle(db: &mut Connection, job: &str) -> String {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let token: String = tx
        .query_row(
            "SELECT child_start_token FROM job_lifecycle WHERE job_id=?1",
            [job],
            |row| row.get(0),
        )
        .unwrap();
    let other = (token.parse::<u64>().unwrap() + 1).to_string();
    tx.execute(
        "UPDATE job_lifecycle SET child_start_token=?2 WHERE job_id=?1",
        params![job, other],
    )
    .unwrap();
    tx.commit().unwrap();
    token
}
