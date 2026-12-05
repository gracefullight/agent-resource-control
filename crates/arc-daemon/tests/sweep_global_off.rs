//! SAFE-013: with ARC globally OFF no new destructive GC starts, and turning
//! it ON again lets the next pass run (global-OFF lane).
//!
//! - `global_off_seam_the_ledger_fence_refuses_new_claims_and_delete_starts_until_on`
//!   (contract seam): the existing ledger fence that every Project and Docker
//!   destructive start passes through reads the committed Governor master
//!   switch.
//! - `global_off_blocks_project_and_docker_starts` (SAFE-013 items 1 and 2):
//!   the production daemon, a registered Git root and the offline docker
//!   stub. OFF is committed and read back through the daemon before a pass,
//!   and while one start waits at its observed barrier after the writer
//!   checks: a resumed or fresh Project removal (staged, before its first
//!   irreversible unlink), and in separate trials a resumed or fresh Docker
//!   removal and BuildKit prune (before the destructive spawn). Fixture
//!   files, the stub's destructive call log and the completed-delete audit
//!   stay unchanged while OFF; after ON each fresh and each resumed start
//!   reaches its effect.
#[path = "sweep_global_off/lab.rs"]
mod lab;
#[path = "support/runtime.rs"]
#[allow(dead_code)] // Shared native support has broader helpers.
mod runtime;
mod support;

use arc_ipc::{
    governor::{GovernorSwitchKey, SetGovernorSwitchRequest},
    sweep::{GcState, SweepKind},
};
use arc_storage::{
    gc_ledger::{self, Candidate, Claim, Discovery, LedgerRow},
    sweep_switch::Gate,
};
use rusqlite::Connection;
use std::path::PathBuf;

/// A migrated database in its own directory, removed on drop.
struct TempDb(PathBuf, Option<Connection>);
impl TempDb {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "arc-global-off-{}-{}",
            std::process::id(),
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let connection = arc_storage::open_and_migrate(dir.join("db")).unwrap();
        Self(dir, Some(connection))
    }
    fn connection(&mut self) -> &mut Connection {
        self.1.as_mut().unwrap()
    }
}
impl Drop for TempDb {
    fn drop(&mut self) {
        drop(self.1.take());
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Commit the Governor master switch as the daemon's writer does.
fn governor(connection: &mut Connection, enabled: bool, tag: char) {
    let revision = arc_storage::governor::get_switch(connection)
        .unwrap()
        .revision;
    let tx = connection.transaction().unwrap();
    let request = SetGovernorSwitchRequest {
        key: GovernorSwitchKey::GovernorEnabled,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", tag.to_string().repeat(32)),
    };
    arc_storage::governor::set_switch(&tx, &request, 50).unwrap();
    tx.commit().unwrap();
    assert_eq!(
        arc_storage::governor::get_switch(connection)
            .unwrap()
            .enabled,
        enabled
    );
}

fn eligible(connection: &Connection, kind: SweepKind, identity: &str) -> LedgerRow {
    let candidate = Candidate {
        kind,
        resource_type: format!("{}_fixture", kind.as_str()),
        resource_identity: identity.into(),
        canonical_path: Some(format!("/fixture/{identity}")),
        canonical_file_identity: Some("1:2".into()),
        ownership_level: "A/Declared".into(),
        ownership_evidence: "registered root".into(),
        gc_reason: "stale build output".into(),
        catalogue_class: "build_output".into(),
        masked_path: format!("~/…/app/{identity}"),
        last_activity_at_ms: Some(10),
        last_activity_evidence: "newest mtime".into(),
        estimated: false,
        estimated_bytes: Some(4096),
    };
    let Discovery::Found(row) = gc_ledger::discover(connection, &candidate, 20).unwrap() else {
        panic!("{identity} was not newly found");
    };
    assert!(gc_ledger::eligible(connection, &row.id, 20).unwrap());
    row
}

fn state(connection: &Connection, row: &LedgerRow) -> GcState {
    gc_ledger::get(connection, &row.id).unwrap().unwrap().state
}

fn delete_starts(connection: &Connection) -> i64 {
    connection
        .query_row(
            "SELECT count(*) FROM audit_events WHERE event_type='gc.delete.started'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn global_off_seam_the_ledger_fence_refuses_new_claims_and_delete_starts_until_on() {
    let mut db = TempDb::new();
    let connection = db.connection();
    // One Project row waits to be claimed; one Docker row is revalidated and
    // about to start its delete.
    let waiting = eligible(connection, SweepKind::Project, "target");
    let started = eligible(connection, SweepKind::Docker, "image");
    assert_eq!(
        gc_ledger::claim(connection, &started.id, 30).unwrap(),
        Claim::Claimed
    );
    assert!(gc_ledger::revalidated(connection, &started.id, 30).unwrap());

    governor(connection, false, 'a');
    assert_eq!(
        gc_ledger::claim(connection, &waiting.id, 40).unwrap(),
        Claim::Gated(Gate::GovernorOff)
    );
    assert_eq!(
        gc_ledger::deleting(connection, &started.id, 40).unwrap(),
        Claim::Gated(Gate::GovernorOff)
    );
    assert_eq!(state(connection, &waiting), GcState::Eligible);
    assert_eq!(state(connection, &started), GcState::Revalidated);
    assert_eq!(delete_starts(connection), 0);

    governor(connection, true, 'b');
    assert_eq!(
        gc_ledger::claim(connection, &waiting.id, 50).unwrap(),
        Claim::Claimed
    );
    assert_eq!(
        gc_ledger::deleting(connection, &started.id, 50).unwrap(),
        Claim::Claimed
    );
    assert_eq!(state(connection, &started), GcState::Deleting);
    assert_eq!(delete_starts(connection), 1);
}

fn completed_deletes(lab: &lab::Lab) -> i64 {
    lab.count("SELECT count(*) FROM audit_events WHERE event_type='gc.delete.completed'")
}

/// No new destructive effect: the fixture files, the volume, the engine's
/// destructive calls and the completed-delete audit are as before.
fn unchanged(
    lab: &lab::Lab,
    files: &[(PathBuf, Vec<u8>)],
    volume: &str,
    calls: &[String],
    completed: i64,
) {
    for (path, bytes) in files {
        assert_eq!(&std::fs::read(path).unwrap(), bytes, "{}", path.display());
    }
    assert!(lab.volume_file(volume).is_file());
    assert_eq!(lab.destructive(), calls);
    assert_eq!(completed_deletes(lab), completed);
}

/// Run one `kind` pass, hold it at `point`, commit and read back OFF, then
/// release it and return the pass result.
fn off_at_barrier(
    lab: &lab::Lab,
    kind: &'static str,
    point: &str,
    held: impl FnOnce(),
) -> arc_ipc::sweep::RunResult {
    lab.arm(point);
    let socket = lab.f.socket.clone();
    let pass = std::thread::spawn(move || lab::run_at(&socket, kind));
    lab::until(point, || lab.reached(point) || pass.is_finished());
    assert!(lab.reached(point), "{kind} pass ended before {point}");
    held();
    lab.governor(false);
    lab.release(point);
    pass.join().unwrap()
}

/// Restart with `rows` left DELETING. Each start in `points` (one per lane)
/// is held at its barrier by restart reconciliation; OFF commits and is
/// read back, then they are released. A new pass is then gated.
fn resumed_off(lab: &mut lab::Lab, rows: &[String], points: &[&str]) {
    for point in points {
        lab.arm(point);
    }
    lab.start();
    lab::until("resumed starts at their barriers", || {
        points.iter().all(|point| lab.reached(point))
    });
    lab.governor(false);
    for point in points {
        lab.release(point);
    }
    // OFF committed before a new pass: the gate stops it. Each run also
    // waits for the lane's reconciliation pass to finish.
    let off = Some("governor off".to_owned());
    assert_eq!(lab.run("project").gate, off);
    assert_eq!(lab.run("docker").gate, off);
    // Every resumed row recorded its outcome (a Docker row may already be
    // rediscovered ELIGIBLE by the gated pass); none is left DELETING.
    let states = lab.states(rows);
    assert!(states.iter().all(|state| state != "DELETING"), "{states:?}");
    assert_eq!(
        lab.count("SELECT count(*) FROM gc_operations WHERE state='DELETING'"),
        0
    );
}

/// Scan only: record the current candidates ELIGIBLE without deleting. A
/// root registered here (`register`) is first scanned with Scan Only on.
fn record(lab: &lab::Lab, register: Option<&std::path::Path>) {
    lab.set(GovernorSwitchKey::SweeperScanOnly, true);
    if let Some(root) = register {
        lab.register(root);
    }
    let project = lab.run("project");
    assert!(project.scan_only && project.candidates >= 1, "{project:?}");
    assert_eq!(lab.run("docker").deleted, 0);
    lab.set(GovernorSwitchKey::SweeperScanOnly, false);
}

const CACHE: &str = "resource_id IN (SELECT id FROM resource_objects \
                     WHERE resource_type='docker_build_cache')";

#[test]
fn global_off_blocks_project_and_docker_starts() {
    let _serial = support::serial();
    let mut lab = lab::Lab::prepare();
    lab.start();
    // The first retention tick's Docker pass prunes the BuildKit cache: the
    // first start after boot follows the committed switch (ON).
    lab::until("first Docker pass", || {
        lab.destructive() == [lab::PRUNE_CALL]
    });
    let work = lab.home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let work = work.canonicalize().unwrap();
    let app = work.join("app");
    let files = lab::stale_repository(&lab.home, &app);
    let target = app.join("target");
    let volume = lab.stale_volume(40);
    record(&lab, Some(&work));
    let mut calls = vec![lab::PRUNE_CALL.to_owned()];
    let completed = completed_deletes(&lab);
    unchanged(&lab, &files, &volume, &calls, completed);
    lab.stop();

    // A crash left the Project removal and the Docker removal started: after
    // restart, OFF commits while each lane's reconciliation holds it at its
    // barrier (the Project member staged, before its first unlink).
    let rows = lab.crash(&format!("NOT {CACHE}"));
    assert_eq!(rows.len(), 2);
    resumed_off(&mut lab, &rows, &["project", "docker-delete"]);
    unchanged(&lab, &files, &volume, &calls, completed);
    // ON: the next passes reach both effects (and the BuildKit prune).
    lab.governor(true);
    let project = lab.run("project");
    assert_eq!(project.deleted, 1, "{project:?}");
    assert!(std::fs::symlink_metadata(&target).is_err());
    let docker = lab.run("docker");
    assert_eq!(docker.deleted, 1, "{docker:?}");
    calls.extend([format!("volume rm {volume}"), lab::PRUNE_CALL.to_owned()]);
    assert_eq!(lab.destructive(), calls);
    let completed = completed_deletes(&lab);
    // New stale candidates for the next trials.
    let files = lab::stale_target(&app);
    let volume = lab.stale_volume(41);
    record(&lab, None);
    unchanged(&lab, &files, &volume, &calls, completed);
    lab.stop();

    // The same for a resumed BuildKit prune, alone in its reconciliation.
    let rows = lab.crash(CACHE);
    assert_eq!(rows.len(), 1);
    resumed_off(&mut lab, &rows, &["docker-prune"]);
    unchanged(&lab, &files, &volume, &calls, completed);

    // A fresh Project removal held with its member staged.
    lab.governor(true);
    let result = off_at_barrier(&lab, "project", "project", || {
        assert!(std::fs::symlink_metadata(&target).is_err(), "staged");
    });
    assert_eq!(result.deleted, 0, "{result:?}");
    unchanged(&lab, &files, &volume, &calls, completed);

    // A fresh Docker removal held after its DELETING commit.
    lab.governor(true);
    let result = off_at_barrier(&lab, "docker", "docker-delete", || {});
    assert_eq!(result.deleted, 0, "{result:?}");
    unchanged(&lab, &files, &volume, &calls, completed);

    // ON lets the next Docker removal reach the engine; its BuildKit prune,
    // held after the DELETING commit, does not start once OFF commits.
    lab.governor(true);
    let removed = format!("volume rm {volume}");
    let result = off_at_barrier(&lab, "docker", "docker-prune", || {
        assert_eq!(lab.destructive().last(), Some(&removed));
        assert!(!lab.volume_file(&volume).exists());
    });
    assert_eq!(result.deleted, 1, "{result:?}");
    calls.push(removed);
    assert_eq!(lab.destructive(), calls);
    for (path, bytes) in &files {
        assert_eq!(&std::fs::read(path).unwrap(), bytes);
    }

    // ON: the next eligible passes reach every remaining effect.
    lab.governor(true);
    let project = lab.run("project");
    assert_eq!(project.deleted, 1, "{project:?}");
    assert!(std::fs::symlink_metadata(&target).is_err());
    lab.run("docker");
    calls.push(lab::PRUNE_CALL.to_owned());
    assert_eq!(lab.destructive(), calls);
    assert_eq!(completed_deletes(&lab), completed + 3);
    lab.stop();
}
