//! TRF-012/TRF-017 storage rules on a migrated database: the claim rows,
//! the holder lookup (states, ancestry, distinct keys), the audit row and
//! the held-entry listing. The admission path itself is exercised through
//! built `arcctl` and a real daemon (`arc-cli --test admission_resources`).
use super::*;
use arc_ipc::traffic::scheduling::ResourceKind;
use std::sync::atomic::{AtomicU64, Ordering};

struct Db(std::path::PathBuf, Connection);
impl Db {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "arc-resource-hold-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let connection = crate::test_open::migrated(&dir.join("db.sqlite3")).unwrap();
        Self(dir, connection)
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn id(n: u32) -> JobId {
    JobId::try_from(format!("{n:032x}")).unwrap()
}

fn ctx(n: u32) -> String {
    format!("{n:064x}")
}

/// One job row and its traffic entry in `state`; a granted entry gets a
/// context (`ctx(n)`) unless `root` names the job whose permit it reuses.
fn job(
    c: &Connection,
    n: u32,
    class: &str,
    state: &str,
    inherited: Option<u32>,
    root: Option<u32>,
) {
    c.execute(
        "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at)
         VALUES(?1,?2,'HOST_LOCAL','SCHEDULED','REGISTERED',1)",
        params![id(n).as_str(), class],
    )
    .unwrap();
    let granted = state != "QUEUED";
    c.execute(
        "INSERT INTO traffic_entries(job_id,state,queued_at_ms,granted_at_ms,generation,root_job_id,context,inherited_context)
         VALUES(?1,?2,1,?3,?4,?5,?6,?7)",
        params![
            id(n).as_str(),
            state,
            granted.then_some(2),
            granted.then_some(1),
            root.filter(|_| granted).map(|r| id(r).as_str().to_owned()),
            (granted && root.is_none()).then(|| ctx(n)),
            inherited.map(ctx),
        ],
    )
    .unwrap();
}

fn claim(kind: ResourceKind, key: &str) -> ResourceClaim {
    ResourceClaim {
        kind,
        key: key.into(),
    }
}

fn claims(c: &Connection, n: u32, list: &[ResourceClaim]) {
    insert(c, &id(n), list, 5).unwrap();
}

fn holder(c: &Connection, n: u32) -> Option<String> {
    Conflict::of(c, &id(n)).unwrap().map(|found| found.holder)
}

#[test]
fn claims_are_stored_as_a_digest_and_the_redacted_key_only() {
    let db = Db::new();
    let c = &db.1;
    job(c, 1, "TEST", "QUEUED", None, None);
    let database = claim(
        ResourceKind::TestDatabase,
        "postgres://localhost:5432/app_test",
    );
    claims(c, 1, &[claim(ResourceKind::Port, "5173"), database.clone()]);
    // A repeated enqueue of the same facts adds nothing.
    claims(c, 1, std::slice::from_ref(&database));
    let rows: Vec<(String, String, String)> = c
        .prepare("SELECT kind,key_digest,display_key FROM job_resource_claims ORDER BY rowid")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "port");
    assert_eq!(rows[0].1, key_digest("port", "5173"));
    assert_eq!(rows[1].2, "postgres://localhost:5432/app_test");
    assert_eq!(rows[1].1.len(), 64);
    // A key with credentials is refused before any row is written.
    job(c, 2, "TEST", "QUEUED", None, None);
    let secret = claim(
        ResourceKind::TestDatabase,
        "postgres://u:s3cret@localhost/app",
    );
    assert_eq!(
        insert(c, &id(2), &[secret], 5),
        Err(JobError::InvalidRequest)
    );
    let count: i64 = c
        .query_row(
            "SELECT count(*) FROM job_resource_claims WHERE job_id=?1",
            [id(2).as_str()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn only_a_granted_or_running_holder_of_the_same_key_outside_the_ancestry_conflicts() {
    let db = Db::new();
    let c = &db.1;
    let port = claim(ResourceKind::Port, "5173");
    let device = claim(ResourceKind::Device, "EMULATOR-1");
    for (n, state) in [
        (1, "RUNNING"),
        (2, "RESERVED"),
        (3, "RETAINED"),
        (4, "QUEUED"),
        (5, "COMPLETED"),
    ] {
        job(c, n, "TEST", state, None, None);
    }
    // Each waiter shares its key with exactly one other entry.
    for (holder, waiter) in [(1, 11), (2, 12), (3, 13), (4, 14), (5, 15)] {
        let key = claim(ResourceKind::Port, &format!("{}", 3000 + holder));
        claims(c, holder, std::slice::from_ref(&key));
        job(c, waiter, "TEST", "QUEUED", None, None);
        claims(c, waiter, &[key, device.clone()]);
    }
    assert_eq!(holder(c, 11), Some(id(1).as_str().to_owned()));
    assert_eq!(holder(c, 12), Some(id(2).as_str().to_owned()));
    assert_eq!(holder(c, 13), Some(id(3).as_str().to_owned()));
    // A queued or finished entry holds nothing.
    assert_eq!(holder(c, 14), None);
    assert_eq!(holder(c, 15), None);
    let found = Conflict::of(c, &id(11)).unwrap().unwrap();
    assert_eq!(
        (found.kind.as_str(), found.display_key.as_str()),
        ("port", "3001")
    );

    // Distinct keys and a job without claims never conflict.
    job(c, 20, "BUILD", "RUNNING", None, None);
    claims(c, 20, std::slice::from_ref(&port));
    job(c, 21, "TEST", "QUEUED", None, None);
    claims(c, 21, &[claim(ResourceKind::Port, "5174")]);
    job(c, 22, "LINT", "QUEUED", None, None);
    assert_eq!(holder(c, 21), None);
    assert_eq!(holder(c, 22), None);

    // A nested job never waits for its own ancestor or a reused member of
    // that tree; an unrelated tree holding the key still conflicts.
    job(c, 30, "TEST", "RUNNING", None, None);
    claims(c, 30, &[claim(ResourceKind::Port, "7000")]);
    job(c, 31, "TEST", "RESERVED", Some(30), Some(30));
    claims(c, 31, &[claim(ResourceKind::Port, "7000")]);
    job(c, 32, "TEST", "RUNNING", Some(30), None);
    job(c, 33, "TEST", "QUEUED", Some(32), None);
    claims(c, 33, &[claim(ResourceKind::Port, "7000")]);
    assert_eq!(holder(c, 33), None);
    job(c, 34, "TEST", "QUEUED", None, None);
    claims(c, 34, &[claim(ResourceKind::Port, "7000")]);
    assert_eq!(holder(c, 34), Some(id(30).as_str().to_owned()));
}

#[test]
fn a_conflict_is_audited_once_with_its_redacted_key_and_held_entries_are_listed() {
    let db = Db::new();
    let c = &db.1;
    let key = claim(
        ResourceKind::TestDatabase,
        "postgres://localhost:5432/app_test",
    );
    job(c, 1, "TEST", "RUNNING", None, None);
    claims(c, 1, std::slice::from_ref(&key));
    job(c, 2, "TEST", "QUEUED", None, None);
    claims(c, 2, std::slice::from_ref(&key));
    job(c, 3, "LINT", "QUEUED", None, None);
    job(c, 4, "BUILD", "QUEUED", None, None);
    let found = Conflict::of(c, &id(2)).unwrap().unwrap();
    audit(c, &id(2), &found, 9).unwrap();
    audit(c, &id(2), &found, 10).unwrap();
    let payloads: Vec<String> = c
        .prepare("SELECT payload_redacted_json FROM audit_events WHERE event_type='job.queued' AND entity_id=?1")
        .unwrap()
        .query_map([id(2).as_str()], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(payloads.len(), 1);
    let payload: serde_json::Value = serde_json::from_str(&payloads[0]).unwrap();
    assert_eq!(
        payload,
        serde_json::json!({"reason": "resource_conflict", "resource_kind": "test_database",
            "resource_key": "postgres://localhost:5432/app_test", "holder_job_id": id(1).as_str()})
    );
    let sequence = |n: u32| -> u64 {
        c.query_row(
            "SELECT sequence FROM traffic_entries WHERE job_id=?1",
            [id(n).as_str()],
            |r| r.get::<_, i64>(0),
        )
        .unwrap() as u64
    };
    let normal = HoldInputs {
        disk_io: DiskIoLevel::Normal,
    };
    let unknown = HoldInputs::default();
    let high = HoldInputs {
        disk_io: DiskIoLevel::High,
    };
    assert_eq!(held_sequences(c, normal).unwrap(), [sequence(2)]);
    assert_eq!(held_sequences(c, unknown).unwrap(), [sequence(2)]);
    // Under High disk I/O pressure Build and Test wait; the Lint does not.
    assert_eq!(held_sequences(c, high).unwrap(), [sequence(2), sequence(4)]);
    c.execute(
        "UPDATE traffic_entries SET state='COMPLETED' WHERE job_id=?1",
        [id(1).as_str()],
    )
    .unwrap();
    assert!(held_sequences(c, normal).unwrap().is_empty());
    assert!(disk_held_class(JobClass::Build) && disk_held_class(JobClass::Test));
    assert!(!disk_held_class(JobClass::Lint) && !disk_held_class(JobClass::DevServer));
}
