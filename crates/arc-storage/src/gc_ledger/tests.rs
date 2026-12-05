use super::*;
use arc_ipc::governor::{GovernorSwitchKey, SetGovernorSwitchRequest};

/// A migrated database in its own directory, removed on drop.
pub(crate) struct TempDb(std::path::PathBuf, Option<Connection>);
impl TempDb {
    pub(crate) fn new(tag: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "arc-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let connection = crate::test_open::migrated(&dir.join("db")).unwrap();
        Self(dir, Some(connection))
    }
    pub(crate) fn connection(&mut self) -> &mut Connection {
        self.1.as_mut().unwrap()
    }
}
impl Drop for TempDb {
    fn drop(&mut self) {
        drop(self.1.take());
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn candidate(kind: SweepKind, identity: &str) -> Candidate {
    Candidate {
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
    }
}

fn audit(connection: &Connection) -> Vec<(String, String)> {
    connection
        .prepare("SELECT event_type,coalesce(entity_id,'') FROM audit_events WHERE event_type LIKE 'gc.%' ORDER BY rowid")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn set(connection: &mut Connection, key: GovernorSwitchKey, enabled: bool) {
    let revision = sweep_switch::state(connection, key).unwrap().revision;
    let tx = connection.transaction().unwrap();
    let request = SetGovernorSwitchRequest {
        key,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "a".repeat(32)),
    };
    crate::governor::set_switch(&tx, &request, 50).unwrap();
    tx.commit().unwrap();
}

fn found(connection: &Connection, c: &Candidate, now: u64) -> LedgerRow {
    match discover(connection, c, now).unwrap() {
        Discovery::Found(row) => row,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_row_walks_every_state_to_verified_with_its_gc_audit_rows() {
    let mut db = TempDb::new("ledger-walk");
    let connection = db.connection();
    let row = found(connection, &candidate(SweepKind::Project, "target"), 100);
    assert_eq!(row.state, GcState::Discovered);
    assert!(eligible(connection, &row.id, 101).unwrap());
    assert_eq!(
        get(connection, &row.id).unwrap().unwrap().state,
        GcState::Eligible
    );
    assert_eq!(claim(connection, &row.id, 102).unwrap(), Claim::Claimed);
    assert_eq!(
        get(connection, &row.id).unwrap().unwrap().state,
        GcState::Claimed
    );
    assert!(revalidated(connection, &row.id, 103).unwrap());
    assert_eq!(
        get(connection, &row.id).unwrap().unwrap().state,
        GcState::Revalidated
    );
    assert_eq!(deleting(connection, &row.id, 104).unwrap(), Claim::Claimed);
    assert_eq!(
        get(connection, &row.id).unwrap().unwrap().state,
        GcState::Deleting
    );
    let done = verified(connection, &row.id, 8192, 105).unwrap();
    assert_eq!(
        (done.state, done.reclaimed_bytes),
        (GcState::Verified, Some(8192))
    );
    let ids = vec![row.id.clone(); 3];
    let events: Vec<_> = audit(connection)
        .into_iter()
        .map(|(e, id)| (e, id == ids[0]))
        .collect();
    assert_eq!(
        events,
        [
            ("gc.candidate.found".to_owned(), true),
            ("gc.delete.started".to_owned(), true),
            ("gc.delete.completed".to_owned(), true)
        ]
    );
    let payload: String = connection
        .query_row(
            "SELECT payload_redacted_json FROM audit_events WHERE event_type='gc.delete.completed'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["reclaimed_bytes"], 8192);
    assert_eq!(payload["masked_path"], "~/…/app/target");
    assert!(!payload.to_string().contains("/fixture/"), "{payload}");
    // Out-of-order transitions are refused and change nothing.
    assert!(!revalidated(connection, &row.id, 106).unwrap());
    assert!(verified(connection, &row.id, 1, 106).is_err());
}

#[test]
fn one_resource_has_one_ledger_row_and_only_one_claim() {
    let mut db = TempDb::new("ledger-claim");
    let connection = db.connection();
    let c = candidate(SweepKind::Project, "dist");
    let row = found(connection, &c, 1);
    assert!(
        matches!(discover(connection, &c, 2).unwrap(), Discovery::Refreshed(r) if r.id == row.id)
    );
    assert!(eligible(connection, &row.id, 3).unwrap());
    assert_eq!(claim(connection, &row.id, 4).unwrap(), Claim::Claimed);
    assert_eq!(claim(connection, &row.id, 4).unwrap(), Claim::Lost);
    assert!(matches!(
        discover(connection, &c, 5).unwrap(),
        Discovery::InFlight(_)
    ));
    // The index refuses a second ledger row for the same resource.
    let resource: String = connection
        .query_row(
            "SELECT resource_id FROM gc_operations WHERE id=?1",
            [&row.id],
            |r| r.get(0),
        )
        .unwrap();
    let duplicate = connection.execute(
        "INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,ledger_kind) VALUES('x',?1,'r','e','DISCOVERED','project')",
        [&resource],
    );
    assert!(duplicate.is_err());
    let count: i64 = connection
        .query_row("SELECT count(*) FROM gc_operations", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    // The same identity under another kind is a conflict, not a second claim.
    let mut docker = c.clone();
    docker.kind = SweepKind::Docker;
    assert_eq!(
        discover(connection, &docker, 6).unwrap_err(),
        JobError::Conflict
    );
}

#[test]
fn the_switch_gate_blocks_claim_and_delete_but_not_scan() {
    let mut db = TempDb::new("ledger-gate");
    let connection = db.connection();
    let row = found(connection, &candidate(SweepKind::Docker, "img"), 1);
    assert!(eligible(connection, &row.id, 2).unwrap());
    set(connection, GovernorSwitchKey::SweeperScanOnly, true);
    assert_eq!(
        claim(connection, &row.id, 3).unwrap(),
        Claim::Gated(Gate::ScanOnly)
    );
    set(connection, GovernorSwitchKey::SweeperScanOnly, false);
    set(connection, GovernorSwitchKey::SweeperEnabled, false);
    assert_eq!(
        claim(connection, &row.id, 4).unwrap(),
        Claim::Gated(Gate::SweeperOff)
    );
    assert_eq!(
        get(connection, &row.id).unwrap().unwrap().state,
        GcState::Eligible
    );
    set(connection, GovernorSwitchKey::SweeperEnabled, true);
    assert_eq!(claim(connection, &row.id, 5).unwrap(), Claim::Claimed);
    assert!(revalidated(connection, &row.id, 6).unwrap());
    // Turned OFF after the claim: the delete still does not start.
    set(connection, GovernorSwitchKey::SweeperEnabled, false);
    assert_eq!(
        deleting(connection, &row.id, 7).unwrap(),
        Claim::Gated(Gate::SweeperOff)
    );
    assert_eq!(
        get(connection, &row.id).unwrap().unwrap().state,
        GcState::Revalidated
    );
    assert!(!audit(connection)
        .iter()
        .any(|(e, _)| e == "gc.delete.started"));
}

#[test]
fn delete_errors_back_off_exponentially_until_the_retry_cap() {
    let mut db = TempDb::new("ledger-backoff");
    let connection = db.connection();
    let c = candidate(SweepKind::Project, "build");
    let mut now = 1_000;
    let mut id = found(connection, &c, now).id;
    for attempt in 1..=MAX_ATTEMPTS {
        assert!(eligible(connection, &id, now).unwrap());
        assert_eq!(claim(connection, &id, now).unwrap(), Claim::Claimed);
        let failure = Failure::Error {
            code: "EIO".into(),
            reclaimed_bytes: Some(10),
        };
        let row = fail(connection, &id, &failure, now).unwrap();
        assert_eq!((row.state, row.attempt_count), (GcState::Failed, attempt));
        assert_eq!(row.reclaimed_bytes, Some(10), "partial success is kept");
        if attempt < MAX_ATTEMPTS {
            assert_eq!(row.next_attempt_at_ms, Some(now + backoff_ms(attempt)));
            assert!(matches!(
                discover(connection, &c, now + backoff_ms(attempt) - 1).unwrap(),
                Discovery::BackingOff(_)
            ));
            now += backoff_ms(attempt);
            id = found(connection, &c, now).id;
        } else {
            assert_eq!(row.next_attempt_at_ms, None);
        }
    }
    assert!(matches!(
        discover(connection, &c, u64::from(u32::MAX)).unwrap(),
        Discovery::Exhausted(_)
    ));
    assert_eq!(backoff_ms(1), BASE_BACKOFF_MS);
    assert_eq!(backoff_ms(2), 2 * BASE_BACKOFF_MS);
    assert_eq!(backoff_ms(30), MAX_BACKOFF_MS);
    let failed = audit(connection)
        .iter()
        .filter(|(e, _)| e == "gc.delete.failed")
        .count();
    assert_eq!(failed, MAX_ATTEMPTS as usize);
}

#[test]
fn a_protection_stops_at_once_without_an_attempt_and_is_re_evaluated() {
    let mut db = TempDb::new("ledger-protect");
    let connection = db.connection();
    let c = candidate(SweepKind::Project, "node_modules");
    let row = found(connection, &c, 1);
    let protected = protect(connection, &row.id, "active process", 2).unwrap();
    assert_eq!(
        protected.protection_reason.as_deref(),
        Some("active process")
    );
    assert!(
        !eligible(connection, &row.id, 3).unwrap(),
        "a protected row is not eligible"
    );
    assert!(
        matches!(discover(connection, &c, 4).unwrap(), Discovery::Refreshed(r) if r.protection_reason.is_none())
    );
    assert!(eligible(connection, &row.id, 5).unwrap());
    assert_eq!(claim(connection, &row.id, 6).unwrap(), Claim::Claimed);
    let failed = fail(
        connection,
        &row.id,
        &Failure::Protected("path changed".into()),
        7,
    )
    .unwrap();
    assert_eq!((failed.state, failed.attempt_count), (GcState::Failed, 0));
    assert!(matches!(
        discover(connection, &c, 7).unwrap(),
        Discovery::Found(_)
    ));
    let events: Vec<_> = audit(connection).into_iter().map(|(e, _)| e).collect();
    assert_eq!(
        events,
        [
            "gc.candidate.found",
            "gc.candidate.protected",
            "gc.candidate.protected",
            "gc.candidate.found"
        ]
    );
}

struct Verdicts(
    SweepKind,
    std::collections::HashMap<String, RecoveryVerdict>,
);
impl DeletingVerifier for Verdicts {
    fn kind(&self) -> SweepKind {
        self.0
    }
    fn verify(&self, row: &LedgerRow) -> RecoveryVerdict {
        self.1[&row.resource_identity].clone()
    }
}

fn to_deleting(connection: &Connection, c: &Candidate) -> String {
    let id = found(connection, c, 10).id;
    assert!(eligible(connection, &id, 11).unwrap());
    assert_eq!(claim(connection, &id, 12).unwrap(), Claim::Claimed);
    assert!(revalidated(connection, &id, 13).unwrap());
    assert_eq!(deleting(connection, &id, 14).unwrap(), Claim::Claimed);
    id
}

#[test]
fn restart_recovery_reads_only_its_kind_and_never_deletes_a_changed_identity() {
    let mut db = TempDb::new("ledger-recover");
    let connection = db.connection();
    let gone = to_deleting(connection, &candidate(SweepKind::Project, "gone"));
    let moved = to_deleting(connection, &candidate(SweepKind::Project, "moved"));
    let resume = to_deleting(connection, &candidate(SweepKind::Project, "resume"));
    let docker = to_deleting(connection, &candidate(SweepKind::Docker, "image"));
    // A Process Reaper row: NULL ledger kind, its own TERMINATING state.
    connection
        .execute_batch(
            "INSERT INTO resource_objects(id,resource_type,resource_identity,ownership_level,created_at,protected,state)
             VALUES('reaper-r','managed_process','job-1','PROVEN',1,0,'TERMINATING');
             INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,started_at)
             VALUES('reaper-op','reaper-r','orphan process','proven','TERMINATING',1);
             INSERT INTO gc_operations(id,resource_id,gc_reason,ownership_evidence,state,started_at)
             VALUES('reaper-op-2','reaper-r','orphan process','proven','DELETING',1);",
        )
        .unwrap();
    let verdicts = Verdicts(
        SweepKind::Project,
        [
            (
                "gone".to_owned(),
                RecoveryVerdict::Deleted {
                    reclaimed_bytes: 77,
                },
            ),
            ("moved".to_owned(), RecoveryVerdict::IdentityChanged),
            ("resume".to_owned(), RecoveryVerdict::Resume),
        ]
        .into(),
    );
    let report = recover(connection, &verdicts, 20).unwrap();
    assert_eq!(report.verified, std::slice::from_ref(&gone));
    assert_eq!(report.protected, std::slice::from_ref(&moved));
    assert_eq!(
        report
            .resume
            .iter()
            .map(|r| r.id.clone())
            .collect::<Vec<_>>(),
        std::slice::from_ref(&resume)
    );
    let state = |id: &str| get(connection, id).unwrap().unwrap();
    assert_eq!(state(&gone).reclaimed_bytes, Some(77));
    assert_eq!(
        state(&moved).protection_reason.as_deref(),
        Some("path changed")
    );
    assert_eq!(state(&resume).state, GcState::Deleting);
    assert_eq!(
        state(&docker).state,
        GcState::Deleting,
        "another kind is untouched"
    );
    let reaper: Vec<(String, String)> = connection
        .prepare("SELECT id,state FROM gc_operations WHERE ledger_kind IS NULL ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        reaper,
        [
            ("reaper-op".to_owned(), "TERMINATING".to_owned()),
            ("reaper-op-2".to_owned(), "DELETING".to_owned())
        ]
    );
    assert!(get(connection, "reaper-op").unwrap().is_none());
    assert!(deleting_rows(connection, SweepKind::Docker)
        .unwrap()
        .iter()
        .all(|r| r.id == docker));
}

#[test]
fn activity_reads_masked_rows_newest_first_per_kind() {
    let mut db = TempDb::new("ledger-activity");
    let connection = db.connection();
    let mut image = candidate(SweepKind::Docker, "sha256:1");
    image.estimated = true;
    image.catalogue_class = "image".into();
    image.last_activity_evidence = "first observed by ARC".into();
    let project = found(connection, &candidate(SweepKind::Project, "target"), 1);
    found(connection, &image, 2);
    protect(connection, &project.id, "open file", 3).unwrap();
    let all = activity(connection, None, 10).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].masked_path, "~/…/app/target");
    assert_eq!(all[0].protection_reason.as_deref(), Some("open file"));
    assert_eq!(all[0].last_activity_evidence, "newest mtime");
    assert_eq!(all[0].estimated_bytes, Some(4096));
    assert_eq!(all[1].kind, SweepKind::Docker);
    assert!(all[1].estimated);
    assert_eq!(all[1].catalogue_class, "image");
    let docker = activity(connection, Some(SweepKind::Docker), 10).unwrap();
    assert_eq!(docker.len(), 1);
    assert_eq!(activity(connection, None, 1).unwrap().len(), 1);
    let wire = serde_json::to_value(&all[0]).unwrap();
    assert_eq!(wire["state"], "DISCOVERED");
    assert!(!wire.to_string().contains("/fixture/"));
}
